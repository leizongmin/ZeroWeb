// part15（2026-11-23 wptfyi-dom DC-2 切片 7）：WICG declarative-partial-updates
// 位置方法族——appendHTML/prependHTML（ParentNode 面）+ beforeHTML/afterHTML/
// replaceWithHTML（ChildNode 面）± Unsafe，及 stream{Append,Prepend,Before,After,
// ReplaceWith}HTML{Unsafe} 次序壳。形制：链尾 IIFE + globalThis 契约
//（part12/13/14 同制——外层 shim IIFE 锁顶层函数，链尾件只走 globalThis）。
// spec：https://github.com/WICG/declarative-partial-updates（patching explainer，
// 正式算法文本未发布）——语义 ground truth = domparsing/tentative 语料三页
//（positional-methods / -with-parser-options / -with-trusted-types）断言面。
//
// 求值次序（语料实证矩阵）：
//   1. parser options：default policy createParserOptions 包装 caller options
//     （仅 enforcement 页；TrustedParserOptions 标记对象跳过——part12 政策方法
//     盖章）。先于层级/父判定（parser-options 页「checks createParserOptions
//     before hierarchy checks」，stream 壳同序）。
//   2. TT createHTML——**仅 Unsafe 变体**（trusted-types 页「does not go / goes
//     via createHTML」：safe 走内建 sanitizer，不经信任管道——反 innerHTML 惯例）。
//     直调 default policy.createHTML（__zwTtSinkValue 会把回调异常包成 TypeError
//     ——语料 assert_throws_exactly 需原样传播；TrustedHTML 实例经 isHTML 通道
//     直通）。回调里对 DOM 的变更（移动节点/prepend 新子）在其后生效——父与参考
//     子判定严格在其后（trusted-types 页三案 mutation 断言）。
//   3. 容器判定：append/prepend → receiver（template 元素路由 .content）；before/
//     after/replaceWith → parentNode——null 静默返回；Document（nodeType 9）与
//     普通 DocumentFragment（nodeType 11 且非 ShadowRoot（host 在席）、非模板
//     contents（__zwTplContents 印））→ HierarchyRequestError（methods 页两案）。
//   4. 解析：__zwSanBridge.fragmentAddedUnsafeInert 统一 inert 物化（part05 新
//     导出——scripting=false 强制，script 物化 inert 不执行，handle 域分流与
//     标记全保留；语料「script kept」断言面），顶层视图列表。
//   5. 消毒：__zwSanResolveOptions({sanitizer: processed.sanitizer}, safe) +
//     __zwSanFilterList——safe 无配置 → 默认实例（script 移除）；processed.
//     sanitizer 在席 → Sanitizer(config)（Unsafe 也应用——parser-options 页
//     「Policy can inject sanitizer」为 Unsafe 面）。
//   6. 插入：container 既有公开插入原语逐个落位（appendChild/insertBefore——
//     registry 记账/R5002 就地建册/t7 锚链/MO/CE 全链继承；IAH handle-only 分支
//     同制）。prepend 参考子在 TT 之后读（trusted-types 页 prepend mutation 案）。
//     replaceWith = 前插全批后 remove 自身（spec dom-childnode-replacewith 两步）。
//   7. 脚本执行：!safe && options.runScripts === true && processed.runScripts ===
//     true && 容器非模板 contents（三门与「Policies can disable scripts but not
//     enable them」一致——caller 请求是前置、policy 可否决不可启用；TrustedParser
//     Options 路径两门同值）。内联（无 src、无 type）script 按文档序 indirect
//     eval（part06 write 面同原语 (0, eval).call(globalThis, …)）；src 外链与
//     type 模块面挂账 FIXME。执行通道不设 TT script 门——enforcement 页语料
//     期望 did_run = true（HTML 串信任已由 createHTML 管道裁决）。
// 消毒/解析底座消费 part13 导出（__zwSanResolveOptions/__zwSanFilterList）与
// part05 导出（__zwSanBridge）；方法分派经 part04 get trap 新分支 late-bound
//（part04 trap 消费 __zwSanSetHtml 同制——getPrototypeOf trap 不影响属性读，
// part05 R1835 实证，proto 链定义对 proxy 不可达）。
(function () {
  'use strict';
  // 原型分派面先行（不受下方重入卫门）：shim 可能同 realm 多次求值，part03
  // 每次都**无条件重建** CharacterData/Text/Comment 原型链（2520/2533/2590——
  // `globalThis.X.prototype = Object.create(...)` 无守卫），本件卫门 return 会把
  // 原型面 stranded 在被替换的旧原型对象上（切片 8 探针 p13c 定谳：foreign
  // doc Comment 经新链找 stream*HTML 全 undefined，而 __zwPosHtml 在席）。分派
  // 为幂等 defineProperty，逐次求值重挂零副作用。
  // 刀k342 exposure 矩阵拆分（methods 页 assert_own_property 面）：ChildNode
  // 族（before/after/replaceWith ± Unsafe）在 Element.prototype **与**
  // CharacterData.prototype；ParentNode 族（append/prepend ± Unsafe）在
  // Element.prototype **与** ShadowRoot.prototype；stream 族同构分流
  //（stream/streamAppend/streamPrepend → Element+ShadowRoot；
  // streamBefore/streamAfter/streamReplaceWith → Element+CharacterData）。
  // 旧单表双 proto 全量装配把 appendHTML 装上了 CharacterData.prototype
  //（spec 无此面）且 ShadowRoot.prototype 缺 own prop（assert_own_property 红）。
  var _POS_CHILD_METHODS = ['beforeHTML', 'beforeHTMLUnsafe',
    'afterHTML', 'afterHTMLUnsafe', 'replaceWithHTML', 'replaceWithHTMLUnsafe'];
  var _POS_PARENT_METHODS = ['appendHTML', 'appendHTMLUnsafe',
    'prependHTML', 'prependHTMLUnsafe'];
  var _POS_STREAM_CHILD_METHODS = ['streamBeforeHTML', 'streamBeforeHTMLUnsafe',
    'streamAfterHTML', 'streamAfterHTMLUnsafe',
    'streamReplaceWithHTML', 'streamReplaceWithHTMLUnsafe'];
  var _POS_STREAM_PARENT_METHODS = ['streamHTML', 'streamHTMLUnsafe',
    'streamAppendHTML', 'streamAppendHTMLUnsafe',
    'streamPrependHTML', 'streamPrependHTMLUnsafe'];
  var _POS_METHODS = _POS_CHILD_METHODS.concat(_POS_PARENT_METHODS);
  var _POS_STREAM_METHODS = _POS_STREAM_CHILD_METHODS.concat(_POS_STREAM_PARENT_METHODS);
  var _posProtoDispatch = function (prop) {
    return function (htmlText, options) {
      var fn = globalThis.__zwPosHtml;
      if (typeof fn !== 'function') return;
      var core = prop.slice(-6) === 'Unsafe' ? prop.slice(0, -6) : prop;
      var pos = core.slice(0, -4); // 去 'HTML' 后缀 → append/prepend/before/after/replaceWith
      return fn(this, pos, htmlText, options, prop.slice(-6) !== 'Unsafe');
    };
  };
  // stream 族分派（切片 8 补——原型面旧只装配非 stream 十方法，foreign doc
  // Comment 的 stream*HTML 直读 undefined：探针 p2a/p13c 定谳）。
  var _posStreamDispatch = function (prop) {
    return function (options) {
      var fn = globalThis.__zwPosStream;
      if (typeof fn !== 'function') return;
      // 位置推导与 part04 get trap 分派同制：先剥 Unsafe 后缀，再去 'HTML'
      // 后缀；streamHTML 无位置后缀 → pos='html'。
      var coreS = prop.slice(-6) === 'Unsafe' ? prop.slice(6, -6) : prop.slice(6);
      var pos = coreS === 'HTML' ? 'html' : coreS.slice(0, -4);
      pos = pos.charAt(0).toLowerCase() + pos.slice(1);
      return fn(this, pos, options, prop.slice(-6) !== 'Unsafe');
    };
  };
  try {
    var _posProtoInstall = function (protoObj, childList, parentList, sChildList, sParentList) {
      if (!protoObj) return;
      var _installList = function (list, maker) {
        for (var _pi3 = 0; _pi3 < list.length; _pi3++) {
          try {
            Object.defineProperty(protoObj, list[_pi3], {
              value: maker(list[_pi3]),
              writable: true, configurable: true, enumerable: false
            });
          } catch (_ePosDef) {} // 单方法隔离——一个 proto 装配失败不拖垮其余面
        }
      };
      _installList(childList, _posProtoDispatch);
      _installList(parentList, _posProtoDispatch);
      _installList(sChildList, _posStreamDispatch);
      _installList(sParentList, _posStreamDispatch);
    };
    _posProtoInstall(globalThis.Element && globalThis.Element.prototype,
      _POS_CHILD_METHODS, _POS_PARENT_METHODS, _POS_STREAM_CHILD_METHODS, _POS_STREAM_PARENT_METHODS);
    _posProtoInstall(globalThis.CharacterData && globalThis.CharacterData.prototype,
      _POS_CHILD_METHODS, [], _POS_STREAM_CHILD_METHODS, []);
    _posProtoInstall(globalThis.ShadowRoot && globalThis.ShadowRoot.prototype,
      [], _POS_PARENT_METHODS, [], _POS_STREAM_PARENT_METHODS);
  } catch (_ePosProto) {}

  if (globalThis.__zwPosHtml) return; // 幂等（shim 重装配边界）——实现体域

  var _hierEx = function (method) {
    return new (globalThis.DOMException || Error)(
      "Failed to execute '" + method + "' on 'ChildNode': The node to be inserted is not valid for insertion into a Document.",
      'HierarchyRequestError');
  };

  // 次序 1：parser options——default policy createParserOptions 包装（仅
  // enforcement；TrustedHTMLParserOptions 品牌对象直通，异常原样传播）。
  // 刀k342 通道化重构：签名扩 sinkName，返回 { options, viaPolicy }——
  //   - viaPolicy=true：政策通道接管（TrustedHTMLParserOptions 实例/政策产物），
  //     Unsafe 变体**跳过 createHTML**（with-parser-options 页
  //     assert_false(createHTMLCalled) 面）。
  //   - viaPolicy=false：无政策通道——safe 走内建消毒；Unsafe 走 createHTML
  //     （no-createParserOptions 页「no-options works with createHTML called」面）。
  // 三参回调（options, "TrustedHTMLParserOptions", sink）——order 页 recorded_type/
  // recorded_sink 断言面；政策缺 createParserOptions 能力且 caller 给了未审
  // options → TypeError（no-createParserOptions 页矩阵——vetting/branded 测试
  // 全部 Unsafe-only，safe 变体不审不入通道：parser-options 页 safe 臂
  // recorded_type === null 钉面）；返回值非对象 → TypeError（part12 wrapper 已抛，
  // 此处兜底同消息）。
  // 刀k385：第 4 参 vetRunScripts（缺省真）——hasRunScripts=false sink（
  // Document.parseHTMLUnsafe）传 false：runScripts 非该接口字典成员，按
  // #615 语义不构成需审面（unvetted-parser-options 页 parseHTMLUnsafe
  // 「as runScripts is not an option」免审直通臂；caller 禁改现有 3 参
  // 调用形——undefined → 缺省真，位置/流面行为零漂移）。
  var _processOptions = function (options, sinkName, safe, vetRunScripts) {
    var _vetRs = vetRunScripts !== false;
    var enforced = typeof globalThis.__zwTtEnforced === 'function' && globalThis.__zwTtEnforced();
    // 刀k495 stage-2：report-only 政策同样进入 options 审链（knife1 留下的
    // 缺口——`!enforced` 单门把 RO 页挡在管道外）。RO 页处置＝违规上报＋不抛
    // ＋透传，由下方 _needsVet／CPO null 分支 RO 臂持有；非 enforced 非 RO
    // 页零变化。
    // https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
    var _roK495 = !enforced && typeof globalThis.__zwTtRoActive === 'function' && globalThis.__zwTtRoActive();
    if ((!enforced && !_roK495) || safe !== false) return { options: options, viaPolicy: false };
    // 刀k385b：管线内部写旁路（part13 旧钩同旗语义——part15 stream 物化重建
    // bracket 置 `__zwSanPoChainBypass` 的 innerHTML 重灌是非观察面 sink；本审门
    // 接管 legacy sink 后旗必须同效，否则重灌触发 default 二次回调＝recorded
    // type/sink 漂移）。同步窗置位恢复，无并发重入。
    if (globalThis.__zwSanPoChainBypass === true) return { options: options, viaPolicy: false };
    var tt = globalThis.trustedTypes;
    var def = (tt && tt.defaultPolicy) || null;
    // 刀k385b：品牌对象直通转普通视图（immutable 页 `"sanitizer" in options ===
    // false` 面——品牌实例零公开成员，载荷 WeakMap 私槽 `__zwTtPoSnaps`；消费端
    // 统一读普通键，本门是唯一转换点）。
    if (options && options.__zwTtParserOptions === true) {
      var _poVw385b = (typeof globalThis.__zwTtPoView === 'function')
        ? globalThis.__zwTtPoView(options) : {};
      return { options: _poVw385b, viaPolicy: true };
    }
    var _hasCPO = !!(def && typeof def.createParserOptions === 'function');
    var _given = options !== undefined && options !== null;
    if (!_hasCPO) {
      if (_given) {
        // 刀k342 r2（pos2 定谳）：vetting-free 选项豁免——无政策 createParserOptions
        // 时仅「需审」字典抛 TypeError（no-createParserOptions 页矩阵：sanitizer
        // 配置/runScripts:true 抛；{runScripts:false}/空字典不抛且照常落位——
        // trusted-types 页「with vetting-free options passes the correct sink
        // name」30 案定谳，旧全量抛形把 inert 字典也拦）。已知键面：sanitizer
        // 任意值需审；runScripts 仅 true 需审；其余键保守需审。
        var _needsVet = false;
        if (options && typeof options === 'object') {
          for (var _vk in options) {
            if (!Object.prototype.hasOwnProperty.call(options, _vk)) continue;
            if (_vk === 'runScripts' && (!_vetRs || options[_vk] !== true)) continue;
            // 刀k346：零 own 键平面 sanitizer 配置＝免审（vettingFreeOptions
            // 「an empty sanitizer config is allowed」案——电池 A/B 定谳 k342
            // 保守键面把 {sanitizer:{}} 也拦＝san 腿 −3P 六案翻红）。Sanitizer
            // 实例（__zwSanCfg 非枚举定义 for-in 恒空——品牌排除）、"default"
            // 预设串、非空 config（removeElements:[] 空数组键也算）仍需审——
            // unvettedSanitizerOptions 五案 throw 面不动。
            if (_vk === 'sanitizer') {
              var _sv = options[_vk];
              if (_sv != null && typeof _sv === 'object'
                && !(typeof globalThis.Sanitizer === 'function' && _sv instanceof globalThis.Sanitizer)) {
                var _svEmpty = true;
                for (var _sk in _sv) {
                  if (!Object.prototype.hasOwnProperty.call(_sv, _sk)) continue;
                  _svEmpty = false;
                  break;
                }
                if (_svEmpty) continue;
              }
            }
            _needsVet = true;
            break;
          }
        }
        if (_needsVet) {
          // 刀k495 stage-2 RO 臂：unvetted options 违规上报（disposition
          // 'report'）＋不抛＋原 options 透传（string 面走 caller _ttHtml
          // knife1 RO 臂）。
          if (_roK495) {
            if (typeof globalThis.__zwTtViolation === 'function') {
              // 刀rpvpos：originalPolicy 传 RO 政策原文（sample 按 CSP3 §6.7.2
              // 'report-sample' opt-in 选择性纳入，须落在被查政策文本内）。
              try { globalThis.__zwTtViolation(sinkName, '',
                typeof globalThis.__zwTtCspState === 'function' ? globalThis.__zwTtCspState().roPolicy : '',
                'report'); } catch (_eK495V) {}
            }
            return { options: options, viaPolicy: false };
          }
          // 刀k385：throw 面补 TT 违规派发（Gap A）——unvetted-parser-options 页
          // `trusted_type_violation_for(TypeError, fn)` 断言序首查 exactly-1
          // violation，仅 throw 无违规＝「a single violation reported」红。sample
          // 载荷恒空串（语料 assert_equals(violation.sample, `${sink.sample}|`)
          // ——violation is for the options, not the string）；blockedURI/
          // effectiveDirective/disposition 走 `_zwTtViolation` 缺省
          //（'trusted-types-sink'/'require-trusted-types-for'/'enforce'）。
          // https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
          // https://github.com/w3c/trusted-types/issues/615
          if (typeof globalThis.__zwTtViolation === 'function') {
            // 刀rpvpos：originalPolicy 传 enforcePolicy 原文（同其他 sink 面；
            // sample 按 CSP3 §6.7.2 'report-sample' opt-in 选择性纳入）。
            try { globalThis.__zwTtViolation(sinkName, '',
              typeof globalThis.__zwTtCspState === 'function' ? globalThis.__zwTtCspState().enforcePolicy : '',
              'enforce'); } catch (_eK385V) {}
          }
          throw new TypeError("Failed to execute '" + sinkName
            + "': The provided options have not been vetted by a Trusted Types policy.");
        }
        return { options: options, viaPolicy: false };
      }
      return { options: {}, viaPolicy: false };
    }
    var out = def.createParserOptions(_given ? options : {}, 'TrustedHTMLParserOptions', sinkName);
    if (out === null || typeof out !== 'object') {
      // 刀k495 stage-2 RO 臂：政策 createParserOptions 非对象产物＝违规上报
      // ＋不抛＋空 options 直通（string 面走 caller _ttHtml knife1 RO 臂）。
      // 政策回调自身异常不在此捕——原样传播（RO 只豁免执法 TypeError，
      // 不吞回调异常，enforced 臂同形）。
      if (_roK495) {
        if (typeof globalThis.__zwTtViolation === 'function') {
          // 刀rpvpos：originalPolicy 传 RO 政策原文（同上 unvetted RO 臂）。
          try { globalThis.__zwTtViolation(sinkName, '',
            typeof globalThis.__zwTtCspState === 'function' ? globalThis.__zwTtCspState().roPolicy : '',
            'report'); } catch (_eK495N) {}
        }
        return { options: {}, viaPolicy: false };
      }
      throw new TypeError("The default policy's createParserOptions must return an object.");
    }
    // 刀k385b：咨询产物恒品牌（part12 wrapper 对 default 政策一切产物品牌化）
    // ——转普通视图下发（消费端 sanitizer/runScripts 普通键读面不变；品牌实例
    // 只在政策直调返回值面暴露）。非品牌产物（异常形态）原样透传零漂移。
    if (out.__zwTtParserOptions === true && typeof globalThis.__zwTtPoView === 'function') {
      return { options: globalThis.__zwTtPoView(out), viaPolicy: true };
    }
    return { options: out, viaPolicy: true };
  };

  // WebIDL DOMString 转换（spec primitive conversion → ToString：Symbol 抛
  // TypeError——本宿主 String() 对 Symbol 非抛（弱化面），sink write 的 chunk
  // 强转需独立门：语料「writing a Symbol to streamHTML()」write 拒绝案）。
  var _p15DomString = function (v) {
    if (typeof v === 'symbol') {
      throw new TypeError('Cannot convert a Symbol value to a string');
    }
    return String(v);
  };

  // 次序 2：TT createHTML 管道（仅 Unsafe）——直调政策方法保回调异常原样传播
  //（__zwTtSinkValue 的 catch 会把异常包成 TypeError，语料 assert_throws_exactly
  // 不兼容）。
  var _ttHtml = function (htmlText, sinkName) {
    var s = String(htmlText);
    var enforced = typeof globalThis.__zwTtEnforced === 'function' && globalThis.__zwTtEnforced();
    if (!enforced) {
      // 刀k495（wptfyi-dom sanitizer-api RO 余域）：RO 页同管道——positional
      // unsafe 族（before/after/replaceWithHTMLUnsafe＋append/prependHTMLUnsafe）
      // 在 report-only 页由监测臂处置（report 违规＋原串透传，不执法）。经
      // `__zwTtSinkValue` 路由：RO 臂零抛（default policy 回调异常原样传播由
      // part14 持有），直调保异常语义约束（上方注释）在 RO 态不受损。TT 实例
      // 早退（isHTML/isScript/isScriptURL 直通）须喂**原值** htmlText——前置
      // String(s) 摧毁实例身份＝RO 臂误报违规（unvetted-report-only 页
      // 「TrustedHTML with an empty sanitizer config is not reported」7 脸
      // 假红根因面）；enforced 臂上方 isHTML(htmlText) 同款查原值。
      // https://w3c.github.io/trusted-types/dist/spec/#the-report-only-policy
      if (typeof globalThis.__zwTtRoActive === 'function' && globalThis.__zwTtRoActive()
          && typeof globalThis.__zwTtSinkValue === 'function') {
        return String(globalThis.__zwTtSinkValue('TrustedHTML', htmlText, sinkName));
      }
      return s;
    }
    var tt = globalThis.trustedTypes;
    if (tt && typeof tt.isHTML === 'function' && tt.isHTML(htmlText)) return s;
    var def = (tt && tt.defaultPolicy) || null;
    if (!def || typeof def.createHTML !== 'function') {
      throw new TypeError("Failed to execute '" + sinkName + "' on 'Element': This document requires 'TrustedHTML' assignment.");
    }
    var _cHtml = def.createHTML(s, 'TrustedHTML', sinkName);
    // default policy 返 null/undefined = 政策拒绝（positional-methods-with-
    // trusted-types「throws TypeError when the default policy rejects the
    // input」42 案；刀k346 印记分域——显式政策直调面空串容忍见 part12
    // _zwTtPolicyMethod，本咨询点是拒绝语义唯一消费面）
    if (typeof globalThis.__zwTtNullBornHas === 'function' && globalThis.__zwTtNullBornHas(_cHtml)) {
      throw new TypeError("The default policy's createHTML callback rejected the input.");
    }
    return String(_cHtml);
  };

  var _isTemplate = function (node) {
    if (!node || node.nodeType !== 1) return false;
    var t = '';
    try { t = String(node.localName || node.tagName || '').toLowerCase(); } catch (_eT) { t = ''; }
    return t === 'template';
  };

  // 次序 3 的层级门：Document / 普通 DocumentFragment 拒绝；ShadowRoot（host
  // 在席）与模板 contents（__zwTplContents 印）豁免（methods 页两案 + 语料矩阵
  // ref.parentNode = template 元素/ShadowRoot 成功臂）。
  var _hierOk = function (parent) {
    if (!parent) return false;
    if (parent.nodeType === 9) return false;
    if (parent.nodeType === 11) {
      var isSR = false;
      try { isSR = parent.host != null; } catch (_eH) { isSR = false; }
      var isTpl = false;
      try { isTpl = parent.__zwTplContents === true; } catch (_eTc) { isTpl = false; }
      return isSR || isTpl;
    }
    return true;
  };

  // script 收集（文档序；子树 walk——**根节点自身入列**：语料输入 script 恒为
  // 顶层 kid，只查子节点的 walk 会整批漏收；nodeBudget 防病态输入二次放大）。
  var _collectScripts = function (roots) {
    var out = [];
    var budget = 4096;
    var walk = function (node) {
      if (budget-- <= 0 || !node) return;
      if (node.nodeType === 1) {
        var tag = '';
        try { tag = String(node.tagName || '').toUpperCase(); } catch (_eTg) { tag = ''; }
        // script 元素自身入列即返回——其内部文本是脚本源，不再下钻（嵌套
        // script 非法面）。
        if (tag === 'SCRIPT') { out.push(node); return; }
      }
      var kids = null;
      try { kids = node.childNodes; } catch (_eK) { return; }
      if (!kids) return;
      for (var i = 0; i < kids.length; i++) walk(kids[i]);
    };
    for (var r = 0; r < roots.length; r++) walk(roots[r]);
    return out;
  };

  // script 内联文本（child text 节点 data 串接——解析视图 text 载体双形态容错）。
  var _scriptText = function (el) {
    var out = '';
    try {
      var kids = el.childNodes || [];
      for (var i = 0; i < kids.length; i++) {
        var c = kids[i];
        if (c && c.nodeType === 3) {
          out += (c.nodeValue != null ? c.nodeValue : (c.data != null ? c.data : ''));
        }
      }
    } catch (_eTx) { out = ''; }
    return out;
  };

  // inert 解析统一底座（位置方法族与 stream 写入体共用）：fragmentAddedUnsafeInert
  // 物化 + 活数组快照 + s118 already-started 盖章。scripting=1 实解析两臂（context/
  // 全文档）都按活文档执行语义剥 script（probe 实证：div context 臂与 null-handle
  // 全文档臂输入 script 均不物化），而语料「script kept」断言要求 script 物化为
  // inert 元素、执行只走调用方 options 门（模板 contents 永不执行——spec contents
  // owner document 无 browsing context → scripting disabled，同 TEMPLATE handle
  // 分支 _uScr=false 先例与 template.innerHTML R5000 片 a 同制）。
  var _p15ParseInert = function (text, hostHandle, isTplContents, isShadowFace) {
    var bridge = globalThis.__zwSanBridge || null;
    var kids;
    if (bridge && typeof bridge.fragmentAddedUnsafeInert === 'function') {
      kids = bridge.fragmentAddedUnsafeInert(text, hostHandle);
    } else if ((isTplContents || isShadowFace) && bridge && typeof bridge.buildBodyTree === 'function') {
      // 降级臂：无 inert 导出的旧桥——模板 contents/ShadowRoot 走 buildBodyTree
      // scripting=false（script 物化），元素 handle 面回落旧导出。
      var _inertBody = bridge.buildBodyTree(text, '', false, true, '');
      kids = (_inertBody && _inertBody.childNodes) ? _inertBody.childNodes : [];
    } else {
      kids = (bridge && typeof bridge.fragmentAddedUnsafe === 'function')
        ? bridge.fragmentAddedUnsafe(text, hostHandle) : [];
    }
    if (!kids || !kids.length) {
      return [];
    }
    // 快照——parse body 内部活数组引用。mock 容器（模板 contents 等）的
    // appendChild/insertBefore 走「预摘旧父」臂（part04 R145 视图 mutation 面），
    // 源数组 splice 移位后逐索引消费把后续 kid 静默漏收（探针 zz-knife-s7-p4/p5
    // 实证：SPAN 先落位后 kids[1] 已 undefined → SCRIPT 整体丢失）。
    kids = kids.slice();
    // s118 同章（part05 _zwSetHtmlUnsafeImpl _uS118 打标点）：解析产物 SCRIPT 盖
    // already-started 章（__zwFragNoExec）——spec prepare the script element：fragment
    // parsing 产物置 already started，物化进活文档不得由引擎插入臂自动执行；
    // 执行只走 options 门。R368 盖 handle 章点转移 run-once 表（part04:8291）。
    // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    var _p15Stamp = function (nd) {
      if (!nd || nd.nodeType !== 1) return;
      var tg = '';
      try { tg = String(nd.tagName || '').toUpperCase(); } catch (_eP15tg) { tg = ''; }
      if (tg === 'SCRIPT') {
        try { nd.__zwFragNoExec = true; } catch (_eP15st) {}
      }
      var kc = null;
      try { kc = nd.childNodes; } catch (_eP15kc) { return; }
      if (kc) for (var ki = 0; ki < kc.length; ki++) _p15Stamp(kc[ki]);
    };
    for (var _p15si = 0; _p15si < kids.length; _p15si++) _p15Stamp(kids[_p15si]);
    return kids;
  };

  // parse 产物 text/comment kid 落引擎代管父（proxy）静默丢弃（probe12 实证：
  // appendChild 零抛、childNodes=0、css 文本不生效；元素 kid 自带 wire 不受影响
  // ——div control children=1）。经 document 原语重建落位（createTextNode 带
  // engine 代管身份——probe14 t2 实证）。引擎代管父不可从 JS 面探测（__zwHandle
  // get trap 域外隐藏——probe14 t1 实证 style/div 双 null），故反转判据：已知
  // mock 族容器（模板 contents __zwTplContents 章 / ShadowRoot face）保持原 kid
  // 直插，其余容器（引擎代管 proxy、普通 mock 元素）一律重建——重建产物在 mock
  // 父下 splice 落位文本读面等价。
  // 刀k347：命名空间保持递归结构克隆（src 子树 → dst 引擎形根）。bridge inert
  // 产物子面（childNodes/nodeType/namespaceURI/attributes）与 part13 消毒 walk
  // 同一消费面读取；子节点经 docK 原语重建（createTextNode/createComment/
  // createElementNS——part01 _nsHandles ns 登记面）即引擎注册形，插入 wire 与
  // createElement 产物同权。无解析面：无 sink 观察面、无树构建隐式重包裹
  // （innerHTML 序列化→上下文重解析往返会为 td 重新隐式补 tr＝sanitizer
  // replaceWithChildrenElements 移除复活，32 子测中毒；HTML-ns 根下重解析不进
  // 外来内容模式＝SVG/MathML 命名空间丢失，~16 子测）。逐节点 namespaceURI
  // 保真优先，缺 ns 时继承父上下文（foreign 子树 mock 缺属性容差）。深度/节点
  // 双预算防病态嵌套二次放大（_collectScripts nodeBudget 同章）。
  // k359（wptfyi-dom）：regK＝容器生效 registry（`_p15Materialize` 解析透传——scoped
  // 容器嵌套子同域关联面；undefined＝缺省域零 delta）。模板 contents 克隆位传
  // undefined（inert 域永不升级）。
  var _p15CloneSubtree = function (src, dstRoot, docK, regK) {
    var NS_HTML = 'http://www.w3.org/1999/xhtml';
    var budget = 4096;
    var rec = function (node, dstParent, nsCtx, depth) {
      if (budget-- <= 0 || depth > 256) return;
      var kids = null;
      try { kids = node.childNodes; } catch (_eCk) { kids = null; }
      if (!kids) return;
      for (var i = 0; i < kids.length; i++) {
        var c = kids[i];
        if (!c) continue;
        var nt = 0;
        try { nt = c.nodeType; } catch (_eCn) { nt = 0; }
        var out = null;
        if (nt === 3 || nt === 4) {
          var tx = '';
          try { tx = (c.nodeValue != null ? c.nodeValue : (c.data != null ? c.data : '')) || ''; } catch (_eCt) { tx = ''; }
          try { out = docK.createTextNode(tx); } catch (_eCt2) { out = null; }
        } else if (nt === 8) {
          var cm = '';
          try { cm = (c.nodeValue != null ? c.nodeValue : (c.data != null ? c.data : '')) || ''; } catch (_eCm) { cm = ''; }
          try { out = docK.createComment(cm); } catch (_eCm2) { out = null; }
        } else if (nt === 1) {
          var tg = '';
          try { tg = String(c.localName || c.tagName || ''); } catch (_eCg) { tg = ''; }
          if (!tg) continue;
          var cns = null;
          try { cns = (c.namespaceURI == null) ? null : String(c.namespaceURI); } catch (_eCns) { cns = null; }
          // k357（wptfyi-dom）：显式 HTML ns 子不继承外来父域——HTML 集成点
          //（foreignObject/desc/title；MathML mi/mo/mn/ms/mtext）下的 XHTML 子
          // 按解析产物真 ns 保 HTML（deep 条目 _zwMEl 兜底 XHTML＝显式），旧规则
          // nsCtx 继承把显式 XHTML 子错拔进外来 ns（zz-k357 E6 div-in-
          // foreignObject 面）。缺 ns 容差继承保持（k347 mock 容差臂）。
          // https://html.spec.whatwg.org/multipage/parsing.html#html-integration-point
          var useNs = null;
          if (cns && cns !== NS_HTML) useNs = cns;
          else if (cns === NS_HTML) useNs = null;
          else useNs = (nsCtx && nsCtx !== NS_HTML) ? nsCtx : null;
          if (useNs) {
            try { out = docK.createElementNS(useNs, tg); } catch (_eCe1) { out = null; }
          }
          if (!out) {
            // k359：scoped 关联臂同 materialize（HTML ns 子——CE 仅 HTML ns 域）。
            try { out = (regK !== undefined)
              ? docK.createElement(tg, { customElementRegistry: regK })
              : docK.createElement(tg); } catch (_eCe2) { continue; }
          }
          try {
            var at = c.attributes;
            if (at) {
              for (var ai = 0; ai < at.length; ai++) {
                var a = at[ai];
                if (a && a.name) {
                  try { out.setAttribute(a.name, a.value == null ? '' : String(a.value)); } catch (_eCa) {}
                }
              }
            }
          } catch (_eCas) {}
          // k356 层 A（wptfyi-dom）：克隆保印（s118 already-started 章镜像）——重
          // 建臂克隆丢 `__zwFragNoExec` 印＝引擎插入臂自动执行①＋walker
          // _p15EvalScripts 再执行②（表族探针 P2 静态形 ×2 实证；波及所有经重建
          // 臂落位的嵌套 script 子树，非表族独有）。克隆产物 SCRIPT 补盖同章：引
          // 擎插臂消费此印抑制自动执行，walker 收集臂（_collectScripts）不消费——
          // k354 单门执行语义不变，双执行收敛单执行。
          // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
          if (String(tg).toUpperCase() === 'SCRIPT') {
            try { out.__zwFragNoExec = true; } catch (_eK356cst) {}
          }
          // k298：TEMPLATE 源 contents 驻 `_zwTplContentKids` 槽（childNodes 空——
          // part03 物化站分流后形态）——克隆件经临时容器收集后同槽复制（spec
          // the-template-element 克隆步骤 contents 随克隆；引擎形 content 视图
          // k280/R5241 同槽名读面）。无槽态回落 childNodes 既有面。
          // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
          try {
            if (String(tg).toUpperCase() === 'TEMPLATE' && c._zwTplContentKids) {
              var _k298SlotK = out._zwTplContentKids = [];
              var _k298Tk = c._zwTplContentKids;
              for (var _k298ti = 0; _k298ti < _k298Tk.length; _k298ti++) {
                var _k298Tmp = (docK && typeof docK.createDocumentFragment === 'function')
                  ? docK.createDocumentFragment() : null;
                if (!_k298Tmp) break;
                _p15CloneSubtree(_k298Tk[_k298ti], _k298Tmp, docK);
                var _k298Ck = null;
                try { _k298Ck = _k298Tmp.childNodes ? _k298Tmp.childNodes.slice() : null; } catch (_eTk298s) { _k298Ck = null; }
                if (_k298Ck) for (var _k298cj = 0; _k298cj < _k298Ck.length; _k298cj++) {
                  if (_k298Ck[_k298cj]) _k298SlotK.push(_k298Ck[_k298cj]);
                }
              }
            }
          } catch (_eTk298p15) {}
          rec(c, out, useNs, depth + 1);
        }
        if (out) {
          try { dstParent.appendChild(out); } catch (_eCp) {}
        }
      }
    };
    rec(src, dstRoot, null, 0);
  };

  var _p15Materialize = function (kid, container, safe) {
    var isTextComment = false;
    try { isTextComment = kid != null && (kid.nodeType === 3 || kid.nodeType === 8); } catch (_eMc) { isTextComment = false; }
    if (!isTextComment) {
      // 刀k342 r3（pos2 前插族 2F + pprobe D2/D3/E/F 探针定谳）：inert parse 产物
      // 元素 kid 无 __zwHandle（fragmentAddedUnsafeInert 桥产物；handle 容器的
      // insertBefore wire 分支全键 __zwHandle——parse kid（无柄）+ textEl wrapper
      // ref（无柄，firstChild 每取新建）双无柄形全落 registry 尾插＝前插位丢失
      //（got "A<p>B</p>" 形）。createElement 产物 kid 同 ref 形正确落位（D2 实证）
      // ——无柄元素 kid 重建为引擎注册形：createElement + 属性复制 + 子树
      // innerHTML 重灌。textEl wrapper ref 面不动（R264 registry 域既有语义）。
      try {
        if (kid != null && kid.nodeType === 1 && kid.__zwHandle == null) {
          // 刀k342 r5（pos3 判读定谳）重建豁免两形——整 kid 保 raw inert 形（pos2
          // 落位语义，永不引擎激活）：
          //   ① script 族 kid——createElement 产物带源文本子，插入即引擎动态激活
          //    （methods 页 runScripts:false 案 did_run=true 30F 根因）；执行权在
          //    管线步骤 7 _p15EvalScripts 单门（_collectScripts 走 raw kids）。
          //   ② 子树含声明式根（shadowrootmode）——innerHTML 重灌不处理
          //    shadowrootmode（methods 页 declarative-SR host.shadowRoot=null
          //    10F 根因）；bridge 解析产物自带声明式根机制（pos2 全绿面）。
          var tagK = String(kid.localName || kid.tagName || '').toLowerCase();
          // ②'（pos5 判读修正）：声明式根探测走 `__zwDeclarativeSR` 印记——解析期
          // 机制已消费 template（contents 移入 SR、宿主元素盖印），序列化串不再含
          // 'shadowrootmode'（innerHTML indexOf 探测恒 miss＝r5 旧形 10F 不动根
          // 因）。宿主 kid 自身印即 SR 载体（part05 _zwResolveRoot180 同键读面）。
          var _dsrMarkK = false;
          try { _dsrMarkK = kid.__zwDeclarativeSR != null; } catch (_eDsrK) { _dsrMarkK = false; }
          var ihPreK = null;
          try { var _ihT = kid.innerHTML; if (typeof _ihT === 'string') ihPreK = _ihT; } catch (_eIh0K) {}
          if (tagK === 'script' || _dsrMarkK
              || (ihPreK != null && ihPreK.indexOf('shadowrootmode') >= 0)) {
            return kid;
          }
          // 豁免③（刀k347）：template kid 保 raw 直插——克隆臂经 childNodes 不经
          // contents 视图（模板内容驻 __zwTplContents 不入 childNodes），innerHTML
          // 重灌臂已废；raw 形等价 pre-k342 插入语义（A 臂模板语料全绿面）。
          if (tagK === 'template') {
            return kid;
          }
          var docK = null;
          try { docK = container.ownerDocument || null; } catch (_eMdK) { docK = null; }
          if (!docK && typeof globalThis.document !== 'undefined') docK = globalThis.document;
          // k359（wptfyi-dom）：容器生效 registry 关联（spec 片段解析 concept-create-element
          // 按上下文对象生效 registry——scoped/shadow/adopted 容器面）。resolve(container)
          // ≠ resolve(docK) 时 createElement 显式 {customElementRegistry} 关联（part03
          // s9 刀①臂——slot 写入＋条目表直构）；null＝null registry 钉扎。同域（detached
          // 无槽回落文档默认、模板 contents owner doc null 域、全局定义页）零 delta——
          // 既有文档默认直构保持。
          // https://html.spec.whatwg.org/multipage/parsing.html#parsing-html-fragments
          var regK359;
          try {
            if (typeof globalThis.__zwCeResolveRegistryOf === 'function') {
              var regC359 = globalThis.__zwCeResolveRegistryOf(container);
              var regD359 = globalThis.__zwCeResolveRegistryOf(docK);
              if (regC359 !== undefined && regC359 !== regD359) regK359 = regC359;
            }
          } catch (_eRegK359) {}
          if (docK && tagK && typeof docK.createElement === 'function') {
            // k357（wptfyi-dom）：壳保外来 ns＋foreign 大小写——mock kid 自带解析
            // 产物真 ns（deep JSON `ns` 字段透传，_zwMEl 兜底 XHTML），旧壳恒
            // createElement(tagK)＝HTML ns＋tagK 小写化丢 foreignObject 壳形
            //（zz-k357 探针定谳：静态 innerHTML 臂 E1/E7 全绿，流式臂 E2-E6 全
            // HTML ns——上下文透传与解析层均正确（D1/D4 直拍 ns 在），唯壳创建
            // 站丢失）。外来 ns 走 createElementNS＋raw localName（svg
            // querySelector('foreignObject') 大小写敏感匹配面）；HTML ns/缺 ns 落
            // 既有臂零变化。子级克隆保真由 _p15CloneSubtree 消费（k347 面递归逐
            // 点真 ns）。spec＝fragment 解析产物按源 token ns 物化。
            // https://html.spec.whatwg.org/multipage/parsing.html#html-fragment-parsing-algorithm
            var nsK = null;
            try { nsK = (kid.namespaceURI == null) ? null : String(kid.namespaceURI); } catch (_eNsK) { nsK = null; }
            var lnK = '';
            try { lnK = String(kid.localName || kid.tagName || tagK); } catch (_eLnK) { lnK = tagK; }
            var freshK = null;
            if (nsK && nsK !== 'http://www.w3.org/1999/xhtml' && typeof docK.createElementNS === 'function') {
              try { freshK = docK.createElementNS(nsK, lnK); } catch (_eNsC) { freshK = null; }
            }
            if (!freshK) {
              // k359：scoped 关联臂——regK359 在席时显式 {customElementRegistry}（null
              // 钉扎同制）；缺省域既有臂零变化。
              freshK = (regK359 !== undefined)
                ? docK.createElement(tagK, { customElementRegistry: regK359 })
                : docK.createElement(tagK);
            }
            try {
              var attrsK = kid.attributes;
              if (attrsK) {
                for (var aiK = 0; aiK < attrsK.length; aiK++) {
                  var aK = attrsK[aiK];
                  if (aK && aK.name) {
                    try { freshK.setAttribute(aK.name, aK.value == null ? '' : String(aK.value)); } catch (_eAsK) {}
                  }
                }
              }
            } catch (_eAtK) {}
            // k356 层 B+C（wptfyi-dom）：shell-first 重放条件——直接子含 foster
            // 元数据（__zwF）∧ 子树含 script。表族 script×foster 交互形（语料
            // shape2 section 包裹族）：批解析把静态 foster 结果烧死在原子克隆树里
            // ＝script 执行时 text/bold 已按解析时 foster 落位，而 spec 逐 token
            // ——script 副作用**之后**的 foster token 落点由副作用后活树态决定
            // （table 被移走 → 流域逃逸 → 静默丢）。原子克隆不可修复，须壳先入
            // 活文档、子按 token 序逐个重放。无 script 的静态 foster 原子形
            //（P1/P3/P5 全绿面）不触发条件零变化。
            var _k356Foster = false;
            try {
              var mcK = kid.childNodes || [];
              for (var miK = 0; miK < mcK.length; miK++) {
                var mK = mcK[miK];
                if (mK && mK.__zwF != null) { _k356Foster = true; break; }
              }
            } catch (_eMrK) { _k356Foster = false; }
            if (_k356Foster) {
              try { if (_collectScripts([kid]).length > 0) freshK.__zwP15ReplayFrom = kid; } catch (_eK356rs) {}
            }
            try {
              // 刀k347：重灌臂废——innerHTML 序列化→上下文重解析往返不保消毒
              // 恒等（机制定谳见 _p15CloneSubtree 章注释），改命名空间保持递归
              // 结构克隆；克隆无解析面，r4+r6 双静默臂（__zwTtBypassNextSink 压
              // ＋__zwSanPoChainBypass bracket）随重灌臂移除（其存在理由＝重解析
              // sink 观察面，克隆无 sink）。ihPreK 仍供 r5② 豁免探测（上方）。
              if (!freshK.__zwP15ReplayFrom) _p15CloneSubtree(kid, freshK, docK, regK359);
            } catch (_eIhK) {}
            return freshK;
          }
        }
      } catch (_eMeK) {}
      return kid;
    }
    // safe 变体对 SCRIPT 容器的 text kid 不物化：文本即脚本源，engine 对已连接
    // script 的文本子追加动态启动执行（probe20 t1 直 appendChild 实证，与流无关
    // 的 engine 面语料 stream-html-script-safe「should not allow script execution」
    // 3F 根因）——safe 语义 = inert，源不落位即不执行（sanitize 剥 script 内容
    // 同向）。Unsafe 变体照常落位（执行语义随 engine，等于直 appendChild）。
    if (safe !== false) {
      var cTag = '';
      try { cTag = String(container && container.tagName || '').toUpperCase(); } catch (_eSct) { cTag = ''; }
      if (cTag === 'SCRIPT' && kid.nodeType === 3) return null;
    }
    var mockSurface = false;
    try {
      mockSurface = container != null
        && (container.__zwTplContents === true
          || (container.nodeType === 11 && container.host != null));
    } catch (_eMs) { mockSurface = false; }
    if (mockSurface) return kid;
    try {
      var docM = null;
      try { docM = container.ownerDocument || null; } catch (_eMd) { docM = null; }
      if (!docM && typeof globalThis.document !== 'undefined') docM = globalThis.document;
      if (!docM) return kid;
      var dataM = null;
      try { dataM = kid.data; } catch (_eMdt) { dataM = null; }
      if (dataM == null) { try { dataM = kid.textContent; } catch (_eMtx) { dataM = null; } }
      dataM = dataM == null ? '' : dataM;
      if (kid.nodeType === 3) return docM.createTextNode(dataM);
      return docM.createComment(dataM);
    } catch (_eMm) {
      return kid;
    }
  };

  // k356 层 B+C（wptfyi-dom）：子级 token 序重放（shell-first 消费端）。真实壳
  // realShell **已插入活文档**；mock 子数组（带 __zwTo/__zwF/__zwFid 元数据——
  // part03 _zwMBuildDeepTreeNode 从 deep JSON 携带）按 token 序逐个：foster 解位
  //（target 活父非 realShell ＝ 流域逃逸静默丢，spec「appropriate place」foster
  // 分支的活树态判定；语料 shape2 elsewhere="<table></table>" 钉形）→ 物化 →
  // 插入 → 逐 kid script 同步执行（k354 语义下沉到嵌套层）。返回是否有 script
  // 已执行——caller 据此置 __zwP15ScriptsDone 跳过 flush 尾整 kid eval（防重执
  // 行；嵌套重放的 script 已按 token 位执行完毕）。
  // FIXME(k356): 深层嵌套（foster 目标与重放壳隔层）与跨写 foster 上下文（open
  // table 元素跨 write 边界存续——本引擎逐写批解析无栈记忆）未实现；语料形
  // （单写批内 table 顶层/一层包裹）全覆盖。
  var _p15ReplayChildren = function (mockParent, realShell, safe, scriptsOn) {
    var kids = null;
    try { kids = mockParent.childNodes; } catch (_eRc) { kids = null; }
    if (!kids || !kids.length) return false;
    var arr = kids.slice();
    arr.sort(function (a, b) { return ((a && a.__zwTo) || 0) - ((b && b.__zwTo) || 0); });
    var fidMap = {};
    var ranAny = false;
    for (var i = 0; i < arr.length; i++) {
      var mock = arr[i];
      if (!mock) continue;
      // foster 解位先于物化（丢弃 kid 永不物化——inert 断言面 CE 不构造）。
      var tgt = null;
      if (mock.__zwF != null) {
        tgt = (mock.__zwF != null && fidMap[mock.__zwF]) ? fidMap[mock.__zwF] : null;
        if (!tgt || tgt.parentNode !== realShell) continue;
      }
      var real = _p15Materialize(mock, realShell, safe);
      if (!real) continue;
      try {
        if (tgt) realShell.insertBefore(real, tgt);
        else realShell.appendChild(real);
      } catch (_eRi) { continue; }
      if (mock.__zwFid != null) fidMap[mock.__zwFid] = real;
      if (real.__zwP15ReplayFrom) {
        // 嵌套 shell-first（重放壳的子自身含 script×foster 交互）递归。
        if (_p15ReplayChildren(real.__zwP15ReplayFrom, real, safe, scriptsOn)) ranAny = true;
      } else if (scriptsOn && _p15Connected(realShell)) {
        _p15EvalScripts(_collectScripts([real]));
        ranAny = true;
      }
    }
    return ranAny;
  };

  // 消毒统一底座（safe 无配置 → 默认实例；processed.sanitizer 在席 → 配置实例——
  // Unsafe 也应用，parser-options 页「Policy can inject sanitizer」为 Unsafe 面）。
  // 底座经 __zwSanBridge 契约域（part13 桥扩展导出——globalThis 直名不在契约）。
  var _p15Sanitize = function (kids, processed, safe, sanPre) {
    if (!kids || !kids.length) return;
    var bridge = globalThis.__zwSanBridge || null;
    var resolve = bridge ? bridge.resolveOptions : null;
    var filter = bridge ? bridge.filterList : null;
    if (typeof filter !== 'function') return;
    // sanPre 在席 = 流创建时快照实例（config 快照语义——流期间调用方变异不
    // 生效，且省逐冲刷 re-resolve）；缺席 = 单发管线即时解析。
    var san = (sanPre !== undefined) ? sanPre : null;
    if (san == null && typeof resolve === 'function') {
      var sanConfig = (processed && typeof processed === 'object') ? processed.sanitizer : undefined;
      san = resolve({ sanitizer: sanConfig }, safe);
    }
    if (san) filter(kids, san, safe);
  };

  // runScripts 有效性门（语料语义锚：stream-html-unsafe「should execute scripts
  // when connected」Unsafe 变体默认允许；runScripts-off 页 options.runScripts:
  // false 显式关；stream-html-run-scripts-option 页 safe 变体 options.runScripts:
  // true 显式开；runScripts-cannot-be-turned-on 页 TT parser-options 不能把 safe
  // 变体开成执行；pass-trusted 页 TT 覆盖可把 Unsafe 关掉）。
  // 刀k342 viaPolicy 分支（positional parser-options 页 runScripts matrix）：
  // `did_run === run_scripts_at_policy && !safe && 非模板 contents`——政策通道
  // 活跃时 **runScripts 单门由政策产物决定，caller 值不读**。positional 调用面
  // 另持 safe===false 前置门（positional safe 变体永不执行——同页 !safe 因子）；
  // stream 面刀k460s2 起同传 viaPolicy（会话 _prS 旗转存 st.viaPolicy——
  // runScripts-can-be-turned-on 页政策产物可把 caller false 翻开＝与 positional
  // 同语义；k342 时「caller 门语义在册」旧注作废）。
  var _p15RunScriptsOn = function (options, processed, safe, viaPolicy) {
    if (viaPolicy === true) {
      return !!(processed && typeof processed === 'object' && processed.runScripts === true);
    }
    if (safe === false) {
      if (options && typeof options === 'object' && options.runScripts === false) return false;
    } else {
      if (!(options && typeof options === 'object' && options.runScripts === true)) return false;
    }
    if (processed && typeof processed === 'object' && processed.runScripts === false) return false;
    return true;
  };

  // close 时连接性门（spec 连接 document 才 ready-to-be-executed；stream-html-unsafe
  // 「should not execute scripts when disconnected」案）——engine proxy 走 isConnected
  //（part04:3324 get trap 服务面）；ShadowRoot face 按 shadow-including 连接性判
  //（宿主连入 document 即连接——variants 页 ShadowRoot target 执行面持位）；mock 面
  //（模板 contents 等）无 isConnected 恒 false（spec contents owner 无 browsing context）。
  // https://dom.spec.whatwg.org/#concept-shadow-including-root
  var _p15Connected = function (node) {
    try {
      var ic = (node && typeof node.isConnected === 'boolean') ? node.isConnected : undefined;
      if (ic === true) return true;
      // 刀k372b（wptfyi-dom，2026-12-14）：plain 子兜底——流物化 script（k369 kick
      // 面 liveRun 等 _p15Materialize 产物）是 R368 盖章 plain 子（宿主身份只贴
      // `__zwHandle`，无 get trap——part03 s111 同族注释），`isConnected` 属性读
      // **undefined**（非 boolean）→ 下方恒 false。k369 勘形「facade 换绑」勘误：
      // zz-k372b-arb10/14 仲裁实证 gate.orig 与 qSA 全列表同 handle（"__n6"）恒一、
      // MO 账零移除、late 映射一致——无第二实例，是 plain 子无 isConnected 服务。
      // 以盖章 handle 反查宿主持久 selector 映射＋qSA 集合扫描同 handle＋contains
      // 双证判连接（querySelector 单匹配在 settle 窗 miss——arb10 qHandle:"null"
      // 而 qsaSet:"__n6"——故核验走集合）。显式 remove 后 qSA 集合无同 handle →
      // 不误 true；未盖章（真 detached createElement 产物）handle 缺 → miss false。
      if (ic === undefined && node) {
        try {
          var _hK372b = node.__zwHandle;
          if (_hK372b != null && typeof globalThis.__zw_selector_for_handle === 'function'
              && typeof globalThis.__zw_contains === 'function') {
            var _selK372b = globalThis.__zw_selector_for_handle(String(_hK372b));
            if (_selK372b) {
              var _hitK372b = false;
              var _qaK372b = document.querySelectorAll(_selK372b);
              for (var _iK372b = 0; _iK372b < _qaK372b.length; _iK372b++) {
                if (String(_qaK372b[_iK372b].__zwHandle) === String(_hK372b)) { _hitK372b = true; break; }
              }
              if (_hitK372b && globalThis.__zw_contains('html', _selK372b) === '1') return true;
            }
          }
        } catch (_eK372b) {}
      }
      try {
        if (node && node.nodeType === 11 && node.host != null && node.host.isConnected === true) return true;
      } catch (_eShc) {}
      // 刀k380b（wptfyi-dom，2026-12-14）：跨文档臂——engine isConnected 按
      // 「可达主文档根」计算，iframe 内容文档整树（含流容器 target）恒 false，
      // 脚本门（flushStashS SCRIPT 臂 kick/内联总闸、_posHtml 步骤 7、foster
      // 重放臂）对 iframe target 恒关 → F7 案 iframe realm 流式脚本零执行
      //（zz-k380b-f7 四臂探针定谳：主文档 inline/data: 双臂执行、iframe 双臂
      // 全零）。spec「connected」＝shadow-including root 是 Document（iframe
      // 文档即满足）——parentNode 走链到任意 Document（nodeType 9）判连接；
      // 真 detached（走到 null）保持 false（stream-html-unsafe disconnected 案
      // 保真）。仅 engine proxy boolean false 形进入本臂（ic===undefined 的
      // plain 子域走 k372b 兜底维持原判）；F12 iframe 移除＝引擎随 iframe 移除
      // 断树查无，且执行点 k369 gate/复验独立兜底。深度帽 64 防代理环。
      // https://dom.spec.whatwg.org/#concept-shadow-including-root
      if (ic === false && node) {
        var _nK380b = node;
        for (var _dK380b = 0; _nK380b != null && _dK380b < 64; _dK380b++) {
          if (_nK380b.nodeType === 9) return true;
          var _pK380b = null;
          try { _pK380b = _nK380b.parentNode; } catch (_ePpK380b) { _pK380b = null; }
          if (_pK380b == null && _nK380b.nodeType === 11 && _nK380b.host != null) {
            try { _pK380b = _nK380b.host; } catch (_eHsK380b) { _pK380b = null; }
          }
          _nK380b = _pK380b;
        }
      }
      // 刀k384（wptfyi-dom，2026-12-14）：跨文档宿主回退臂——open 文档孤儿 body
      // 形：iframe 浏览上下文文档经 document.open() 持开后，write/流物化树（K212
      // 通道 _tree 桥，_zwMBuildBodyTree 剥壳 append）的 facade parentNode 链在
      // body 处断（zz-k384d C1 探针定谳：DIV>BODY>null 而 contentDocument.body
      // 在线＝双 body 分裂；srcdoc/load 解析器物化形链可达 Document，C2 对照）
      // → 上一臂 walk 至 null 误判断开 → 流式 inline/defer/外链脚本静默零执行
      //（stream-html-stylesheet-does-not-block-scripts 3F＋bs F5 同形；「pending
      // stylesheet」命名为红鲱鱼——zz-k384 N 臂无链接同红定谳）。回退判据：容器
      // ownerDocument ≠ 主文档（跨文档域，主文档 detached 形零路径变化）且主文
      // 档存在 contentDocument 同一性宿主 iframe 且宿主在主文档树内连接＝
      // browsing context 活 → 判连接（spec parser-inserted 脚本执行前提＝文档的
      // browsing context 存活，非 shadow-including 可达性——孤儿父链是引擎桥
      // 伪影非弃文档）。宿主已移除形（F12）qSA 扫描 miss 或 isConnected false
      // → 维持 false，exec 点 k380b H6 缓存门独立拦。主文档容器零扫描零变化。
      if (ic === false && node) {
        var _odK384 = null;
        try { _odK384 = (node.nodeType === 9) ? node : (node.ownerDocument || null); } catch (_eOdK384) { _odK384 = null; }
        if (_odK384 && _odK384 !== globalThis.document
            && typeof document.querySelectorAll === 'function') {
          try {
            var _ifsK384 = document.querySelectorAll('iframe');
            for (var _ifI384 = 0; _ifI384 < _ifsK384.length; _ifI384++) {
              var _ifDocK384 = null;
              try { _ifDocK384 = _ifsK384[_ifI384].contentDocument || null; } catch (_eIfD384) { _ifDocK384 = null; }
              if (_ifDocK384 === _odK384) {
                try { if (_ifsK384[_ifI384].isConnected === true) return true; } catch (_eIfC384) {}
                break;
              }
            }
          } catch (_eIfK384) {}
        }
      }
      return false;
    } catch (_eCn) {}
    return false;
  };

  // 刀k433（wptfyi-dom）：授权写产物解章＋TT 信任章（_posHtml step 5.5 调用——
  // 解析时点、先于 step 6 插入/物化：R368 handle 盖章把 __zwFragNoExec 章转移
  // run-once already-started，解章必须早于该点）。授权域（runScripts 过审门/
  // viaPolicy）内产物不再 inert：解章＋TT 信任章后不执行，连接容器由 step 7
  // _p15EvalScripts 求值/启动，断连容器待连接时点由 s111 插入臂经
  // _zwScriptMaybeStartDynamic 启动（inline 与外链同面；run-once 表互斥防重
  // 触发）。TT 信任章同 part05 _zwUnsafeRunScripts 刀k385 章（授权写产物体
  // 文本非 author sink 赋值，prepare consult 免转换）。
  // https://github.com/whatwg/html/pull/12495
  // https://w3c.github.io/webappsec-trusted-types/dist/spec/#enforcement-in-scripts
  var _p15ReleaseFragScripts = function (scripts) {
    for (var s433 = 0; s433 < scripts.length; s433++) {
      var sc433 = scripts[s433];
      if (!sc433) continue;
      try { if (sc433.__zwFragNoExec) sc433.__zwFragNoExec = false; } catch (_eK433rs) {}
      try { if (typeof globalThis.__zwTtScriptTrustStamp === 'function') globalThis.__zwTtScriptTrustStamp(sc433); } catch (_eK433rt) {}
    }
  };

  // 内联 script 求值（src/type 面挂账 FIXME；调用方持三门）。
  // noCs：跳过 currentScript 栈窗（shadow 容器流——spec 脚本元素栈不收录
  // shadow 树内脚本，currentScript 恒 null；stream-html-parser-blocking-script
  // F6 shadow 案判据面）。
  var _p15EvalScripts = function (scripts, noCs) {
    for (var s = 0; s < scripts.length; s++) {
      var sc = scripts[s];
      var src = '';
      try { src = String((sc.getAttribute && sc.getAttribute('src')) || ''); } catch (_eSrc) { src = ''; }
      var ty = '';
      try { ty = String((sc.getAttribute && sc.getAttribute('type')) || ''); } catch (_eTy) { ty = ''; }
      // FIXME(spec-gap): type 分类（module/classic 求值域）随脚本通道深项刀位
      // ——src 外链臂已入 k369（flushStashS SCRIPT 物化臂 blocked 链）。
      // 刀k433（wptfyi-dom）：外链臂——授权面 src 产物解章＋TT 信任章＋prepare
      // 单门直呼（part05 _zwUnsafeRunScripts 同面：connected/already-started/
      // type/nomodule/for-event 门全套在 MaybeStartDynamic；fetch/exec/run-once
      // 记账在 _zwPrepareSrcScript 门内）。async 语义：取回异步任务不 parser
      // block（whatwg/html#13079 判据面——external scripts execute as async）。
      // 印只挡引擎插入臂不挡本显式发起（k369 同判读）。type-only 内联（无 src）
      // 维持下方 continue（module 内联求值域 FIXME 挂账不变）。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
      if (src) {
        // 刀k433 v3：解章/TT 章已前移到 step 5.5（解析时点，先于 step 6 插入——
        // R368 handle 盖章把 FragNoExec 章转移 run-once already-started，晚于此
        // 的解章被 already-started 门永久拦截；探针 p7/p8 定谳 run-once 已置位
        // 而 fetch 未发起）。本臂只补 prepare 单门直呼。
        try { if (typeof globalThis._zwScriptMaybeStartDynamic === 'function') globalThis._zwScriptMaybeStartDynamic(sc); } catch (_eK433ms) {}
        continue;
      }
      if (ty) continue;
      // 刀k433 v3：step 6 插入时点 s111 钩（授权面产物章已解）先于 step 7
      // 求值同一 inline 件——msd inline 臂求值尾置 run-once 表，此处按同表
      // 消费防双呼（探针 p6-T1 inlineRan=2 定谳双呼）。src 臂由 msd
      // already-started 门自防，本查只护 inline 直评面；带章产物（safe/模板
      // 域）插入钩早退无表项，step 7 求值不变。表读与 msd _started109 同构。
      // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
      var _k433Started = false;
      try {
        var _k433Sel = sc.__zwSelector;
        var _k433Hdl = sc.__zwHandle;
        _k433Started = (_k433Sel != null && !!(globalThis._zwScriptStarted
                            && globalThis._zwScriptStarted[_k433Sel]))
          || (_k433Sel != null && !!(globalThis._zwParserDelivered
                            && globalThis._zwParserDelivered[_k433Sel]))
          || (_k433Hdl != null && !!(globalThis._zwRanScripts
                            && globalThis._zwRanScripts[_k433Hdl]))
          // 刀k433b：key-less 域 WeakSet 消费（与 msd 顶 consult 注册点成对，
          // probe14 T2 shadow 双呼定谳——两执行点表基防线罩不住无键产物）。
          || ((_k433Sel == null && _k433Hdl == null)
              && !!(globalThis._zwK433KeylessRan
                    && globalThis._zwK433KeylessRan.has(sc)));
      } catch (_eK433st) { _k433Started = false; }
      if (_k433Started) continue;
      var code = _scriptText(sc);
      if (code) {
        // 刀㉙返修三g（k29 配置 F dp 电池 20F 判读）：位置式内联体免门遮蔽——
        // `(0, eval)` 过 globalThis.eval，eval 门在位时（strict 车道体前检查点
        // 装置，返修三f）体是 String 实参 → TT face → default policy 无
        // createScript → EvalError 被 catch 吞 → 插入脚本静默跳过
        //（domparsing positional-methods-with-parser-options did_run 20F 实证；
        // 测试自移除 script 后延后执行取消）。「run a classic script」不是
        // eval 编译（刀㉘ 契约，part03 s109 臂/part06 写面同形遮蔽）——
        // 页面显式 eval 面（SHIMW 门管辖域）与脚本执行体分流。
        // https://html.spec.whatwg.org/multipage/webappapis.html#run-a-classic-script
        // 刀k369（wptfyi-dom）：s341 currentScript 栈窗（part04 R387 内联臂同法
        // ——per-document 栈挂当前连接文档，执行窗 push 元素身份、finally pop）
        // ＋求值抛错改道 report the exception（part03 k270 同语义——旧臂 catch
        // 吞点，「streamHTMLUnsafe continues parsing after runtime script error」
        // window.onerror 判据恒假红）。
        // https://html.spec.whatwg.org/multipage/webappapis.html#dom-document-currentscript
        // 刀k380b（wptfyi-dom，2026-12-14）：跨文档绑定求值——引擎单一 JS realm，
        // iframe 内容文档的流式 inline 体落主域 eval 时 window/document 全落主
        // 全局（zz-k380b-f7b/f7c 定谳：contentWindow 是 facade 属性存储，其 eval
        // 写入落主 window）。ownerDocument.defaultView 在场且非主 window 时走
        // R206 合并作用域同形（part01 _zwLoadIframeEntry srcdoc 臂：window/self/
        // document 形参绑定 iframe facade——zz-k380b-f7d 探针证原生 inline/data:
        // 体经此通道完整可执行、new Function 编译面免 eval 门遮蔽）。顶层 var/
        // 函数声明局部域＝既有 R206 合并作用域语义，非本刀新增面。主文档体
        // defaultView === 主 window → 原生 eval 路径零变化。currentScript 栈同
        // 挂 owner 文档（s341 per-document 栈序）。
        var _odK380b = null;
        try { _odK380b = sc.ownerDocument || null; } catch (_eOdK380b) { _odK380b = null; }
        var _winK380b = null;
        try { _winK380b = (_odK380b && _odK380b.defaultView) || null; } catch (_eDvK380b) { _winK380b = null; }
        var _xdocK380b = !!(_odK380b && _winK380b && _winK380b !== globalThis);
        var _csDocK = _xdocK380b ? _odK380b : globalThis.document;
        var _csStK = null;
        if (!noCs && _csDocK) {
          try {
            _csStK = _csDocK.__zwScriptElStack
              || (_csDocK.__zwScriptElStack = []);
            _csStK.push(sc);
          } catch (_eCsK) { _csStK = null; }
        }
        try {
          if (_xdocK380b) {
            new Function('window', 'self', 'document', code).call(_winK380b, _winK380b, _winK380b, _odK380b);
          } else {
            (0, (typeof globalThis.__zwNativeEval === 'function' ? globalThis.__zwNativeEval : eval)).call(globalThis, code);
          }
        } catch (_eEv) {
          if (typeof globalThis._zwReportListenerError === 'function') {
            try { globalThis._zwReportListenerError(_eEv, null); } catch (_eEvR) {}
          }
        } finally {
          if (_csStK) { try { _csStK.pop(); } catch (_eCsP) {} }
        }
        // 刀k433 v4：直评尾置 run-once（msd inline 臂 part03:7825 同构——
        // sel → _zwScriptStarted、else handle → _zwRanScripts）。消费门与
        // 登记尾成对，插入钩（msd）与 step 7 直评两路执行互斥且与次序无关
        //（探针 p5-A prepend 形 v4 定谳：step 7 先评无表项放行 → 后到 msd
        // 再评＝双呼；append 形次序相反则无感）。
        try {
          if (_k433Sel != null) {
            (globalThis._zwScriptStarted = globalThis._zwScriptStarted || {})[_k433Sel] = true;
          } else if (_k433Hdl != null) {
            (globalThis._zwRanScripts = globalThis._zwRanScripts || {})[_k433Hdl] = true;
          } else {
            // 刀k433b：key-less 预评登记尾（与 msd inline 臂预评成对，次序无关
            // 互斥——消费点＝msd 顶 consult＋本门）。
            (globalThis._zwK433KeylessRan = globalThis._zwK433KeylessRan || new WeakSet()).add(sc);
          }
        } catch (_eK433sr) {}
      }
    }
  };

  // 核心管线（次序 1-7）。
  // 刀k342 script-safe 门（whatwg/html#12753——positional-html-into-script-safe
  // 页矩阵，**仅 safe 变体**）：接收者（ParentNode 面）或目标父（ChildNode 面）
  // 是 script 元素（localName 'script'——任意 ns/前缀含 x:script、SVG script）
  // → **静默 no-op**（undefined 返回、零变异零执行、options 不审）。先于
  // parser options（silent 语义全遮蔽——options 案 expect undefined 而非
  // TypeError）。live localName 读（不经 _zwTagFast 缓存——跨测试句柄键复用
  // 毒化实证：DIV 控件误杀）。Unsafe 变体不在本 PR 钉面，不设门。
  var _k342ScriptFace = function (node) {
    try {
      if (node == null || node.nodeType !== 1) return false;
      var ln = String(node.localName || '').toLowerCase();
      // 前缀容差：引擎 localName 对 createElementNS 前缀产物可能回全限定名
      //（'x:script'——script-safe 页 SVG/HTML 前缀案门域）。
      if (ln !== 'script' && ln.slice(-7) !== ':script') return false;
      // ns 域收窄（刀k342，pos1 script-safe 页定谳）：script element = HTML ns
      // 或 SVG ns；自定义 ns（http://example.com/custom）的 'script' 形元素不属
      // script-safe 门域（§7 对照案 setHTML 须正常落位）。
      // https://github.com/whatwg/html/pull/12753
      var ns = null;
      try { ns = node.namespaceURI; } catch (_eNsK342) { ns = null; }
      return ns == null || ns === '' || ns === 'http://www.w3.org/1999/xhtml'
        || ns === 'http://www.w3.org/2000/svg';
    } catch (_eSf) { return false; }
  };
  var _posHtml = function (self, pos, htmlText, options, safe) {
    if (safe !== false) {
      // 刀k342 门域分工（pos1 script-safe 页 §5 对照案定谳）：接收者 script 门
      // 仅 ParentNode 族（append/prepend——目标容器即接收者）；ChildNode 族
      //（before/after/replaceWith）插目标 = 父容器——接收者 script + 非脚本父
      // 须正常落位（「uses div as context and inserts markup」矩阵），仅父为
      // script 时静默 no-op。
      if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
        var _par0 = null;
        try { _par0 = self.parentNode; } catch (_eP0) { _par0 = null; }
        if (_k342ScriptFace(_par0)) return undefined;
      } else {
        if (_k342ScriptFace(self)) return undefined;
      }
    }
    var cap = pos.charAt(0).toUpperCase() + pos.slice(1);
    // 刀k342：sink/错误消息方法名 = 真实方法拼写（pos 小写起——'beforeHTMLUnsafe'，
    // 非 'BeforeHTMLUnsafe'——TT 页 expected_sink 精确断言，pos1 定谳）。
    var sinkBase = pos + 'HTML' + (safe ? '' : 'Unsafe');
    // 刀k342 sink 名（createParserOptions 第 3 参 + createHTML sink 通道共用）：
    // ChildNode 族（before/after/replaceWith）→ `Node ${method}`；ParentNode 族
    // → `${Element|ShadowRoot} ${method}`（with-trusted-types 页 expected_sink
    // 矩阵；ShadowRoot 面按 receiver 形态判）。
    var _sinkIface = 'Element';
    if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
      _sinkIface = 'Node';
    } else {
      try {
        if (self != null && self.nodeType === 11 && self.host != null) _sinkIface = 'ShadowRoot';
      } catch (_eSi) {}
    }
    var sinkName = _sinkIface + ' ' + sinkBase;
    // 1. parser options（先于一切层级判定；异常原样传播）
    var _pr = _processOptions(options, sinkName, safe);
    var processed = _pr.options;
    // 2. TT createHTML（仅 Unsafe 且政策通道未接管——viaPolicy=true 时跳过，
    // with-parser-options 页 assert_false(createHTMLCalled) 面；DOMString 强转
    // 与 innerHTML/setHTML 同制）
    var text = (_pr.viaPolicy || safe) ? String(htmlText) : _ttHtml(htmlText, sinkName);
    // 3. 容器判定
    var container = self;
    var refNode = null;
    var isReplace = false;
    if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
      var parent = null;
      try { parent = self.parentNode; } catch (_eP) { parent = null; }
      if (parent == null) return; // 无父静默返回（trusted-types 页 null-parent 臂——TT 已先评）
      if (!_hierOk(parent)) throw _hierEx(sinkBase);
      // 刀k342 元素父 HRE 门（positional-template-child 页 + methods 页矩阵）：
      //   - template 元素作父 → HRE（直接子形态——contents 子经刀k342 反链
      //     plainParent 读到的是 contents 视图本体（nodeType 11），不再走元素
      //     分支；handle 形模板元素与 contents 视图共享 _handleChildren 数组，
      //     childNodes 成员判据恒真不可用——probe pos1 六 F 实证）。
      //   - html 元素作父（connected body/head + disconnected html 两案）→ HRE。
      if (parent.nodeType === 1) {
        if (_isTemplate(parent)) {
          throw _hierEx(sinkBase);
        } else {
          var _pTag = '';
          try { _pTag = String(parent.localName || parent.tagName || '').toLowerCase(); } catch (_ePt) {}
          if (_pTag === 'html') throw _hierEx(sinkBase);
          container = parent;
        }
      } else {
        // fragment 形父（ShadowRoot / 模板 contents 视图 / 引擎内容视图）——
        // _hierOk 放行形态即容器本体。
        container = parent;
      }
      refNode = self;
      isReplace = pos === 'replaceWith';
    } else {
      // 刀k342：receiver 为 html 元素 → HRE（methods 页 connected
      // documentElement + disconnected html 两案——ParentNode 族无父概念，
      // 判 receiver 本位）。
      var _selfTag = '';
      try { _selfTag = String(self.localName || self.tagName || '').toLowerCase(); } catch (_eSt) {}
      if (self != null && self.nodeType === 1 && _selfTag === 'html') throw _hierEx(sinkBase);
      if (_isTemplate(self)) {
        // ParentNode 面 receiver 为 template 元素 → 路由 contents（HTMLTemplateElement
        // 继承 Element.prototype，方法体内路由；spec 面矩阵 object=template）。
        try {
          var tplC = self.content;
          if (tplC) container = tplC;
        } catch (_eC) {}
      }
    }
    var isTplContents = false;
    try { isTplContents = container != null && container.__zwTplContents === true; } catch (_eTc2) {}
    // 4. 解析（统一 inert 底座——handle 的 ctxNs/ctxTag/shadow 分流与
    // __zwFragHostHandle/parentNode 标记在 _p15ParseInert 消费面保留）。
    var hostHandle = null;
    try { hostHandle = (container && container.__zwHandle != null) ? container.__zwHandle : null; } catch (_eHd) { hostHandle = null; }
    // 刀k342：模板 contents 视图容器无 handle——经 __zwTplHost 反查宿主模板
    // 元素 handle 作解析上下文（in-template 插入模式——`<td>` 保形，methods 页
    // "parses using <template> host as context" 矩阵；null 句柄 = 全文档上下文
    // 会把 `<td>` 丢弃）。
    if (hostHandle == null && isTplContents) {
      try {
        var _tplHost = container.__zwTplHost;
        if (_tplHost && _tplHost.__zwHandle != null) hostHandle = _tplHost.__zwHandle;
      } catch (_eTplHost) {}
    }
    var _isShadowFace = false;
    try {
      _isShadowFace = container != null && container.nodeType === 11 && container.host != null;
    } catch (_eSh) { _isShadowFace = false; }
    var kids = _p15ParseInert(text, hostHandle, isTplContents, _isShadowFace);
    // 5. 消毒
    _p15Sanitize(kids, processed, safe);
    // 5.5 刀k433（wptfyi-dom）：授权写产物解析时点解章＋TT 信任章——须先于
    // step 6 插入：script raw 件入容器时 part04 R368 盖 handle 章把
    // __zwFragNoExec 章同步转移 run-once 表 already-started（s118 移动换代
    // 转移章），解章晚于该点＝外链臂/断连连接臂启动被 already-started 门
    // 永久拦截（solo 探针 p7/p8 定谳：run-once 已置位而 fetch 未发起、fresh
    // createElement 对照全通）。safe===true / 模板 contents 产物保章（inert
    // 永久——k342 safe 门与 target_type !== template.content 门同域）。
    // k406 facade 同判读（解章在方法调用起点，先于一切插入机械）。断连容器
    // 解章后不执行：连接时点插入臂经 _zwScriptMaybeStartDynamic 启动（TT
    // 信任章同 part05 _zwUnsafeRunScripts 刀k385 章——授权写产物体文本非
    // author sink 赋值，prepare consult 免转换）。
    // https://github.com/whatwg/html/pull/12495
    // https://w3c.github.io/webappsec-trusted-types/dist/spec/#enforcement-in-scripts
    if (!isTplContents && safe === false
        && _p15RunScriptsOn(options, processed, safe, _pr.viaPolicy)) {
      _p15ReleaseFragScripts(_collectScripts(kids));
    }
    // 5.6 刀k547（wptfyi-html）：declarative partial updates positional setter 面——
    // 解析片段内 template[for] 即席补丁（html-setters append/prepend/before/after/
    // replaceWithHTMLUnsafe 语料形）。消毒后、插入前应用（marker PI 经消毒判决
    // 存活后才可被命中）；scope=解析片段伪根（目标树既有 marker 不可及＝not-patch
    // 判据）；docOverride 跟随容器文档（ShadowRoot 容器缺 ownerDocument 回落主
    // 文档工厂）。regex 预门零成本快路径。
    // spec: https://github.com/WICG/declarative-partial-updates
    if (kids.length && /<template[^>]*\sfor\s*=/i.test(String(text))
        && typeof globalThis.__zwDpuApplyScoped === 'function') {
      var _k547DocP = null;
      try { _k547DocP = (container && container.ownerDocument) || null; } catch (_eK547odP) { _k547DocP = null; }
      try {
        globalThis.__zwDpuApplyScoped({ nodeType: 11, childNodes: kids }, _k547DocP || undefined);
      } catch (_eK547DpuP) {}
      // 遍毕清扫兜底：inert 解析产物 parentNode 指向解析内部 mock（非本 kids
      // 数组持有者）时 scoped 清扫通道①「成功」但不落本数组（probe3 #7/#8/#10
      // tpl=left 实证；builder-childNodes 直连形——part03 iAH/innerHTML 陷阱
      // 通道①即落本数组无需兜底）——就地按 consumed 章补摘（章与 sweep 互证，
      // 双摘幂等）。
      for (var _k547sw = kids.length - 1; _k547sw >= 0; _k547sw--) {
        var _k547sc = false;
        try { _k547sc = kids[_k547sw].__zwDpuConsumed === true; } catch (_eK547swE) {}
        if (_k547sc) kids.splice(_k547sw, 1);
      }
    }
    // 6. 插入（prepend 参考子在 TT 后读——trusted-types 页 prepend mutation 案；
    // after 参考子 = self 后继快照，null = 尾插；replaceWith 前插全批后移除自身）
    var insertRef = refNode;
    if (pos === 'after' && refNode) {
      try { insertRef = refNode.nextSibling || null; } catch (_eNs) { insertRef = null; }
    }
    for (var i = 0; i < kids.length; i++) {
      var kid = kids[i];
      if (!kid) continue;
      kid = _p15Materialize(kid, container, safe);
      if (!kid) continue;
      if (pos === 'append') container.appendChild(kid);
      else if (pos === 'prepend') container.insertBefore(kid, container.firstChild || null);
      else container.insertBefore(kid, insertRef);
    }
    if (isReplace && refNode) {
      // 摘除走容器原语（spec dom-childnode-replacewith 移除步 = 父 removeChild）——
      // refNode.remove() 的元素臂经引擎 registry 寻父（sel/handle wire），mock 容器
      //（模板 contents 视图）父形态引擎侧无父 → lenient no-op，ref 滞留（语料
      // 「Position check: replaceWithHTML (template.content)」18F 根因）。mock
      // removeChild 按身份 splice（part04 R145 视图），引擎父形态语义等价。
      try {
        container.removeChild(refNode);
      } catch (_eRm) {
        try { if (typeof refNode.remove === 'function') refNode.remove(); } catch (_eRm2) {}
      }
    }
    // 7. 脚本执行（runScripts 有效性门 + 模板 contents 永不执行——语料
    // target_type !== "template.content" 门；src/type 面挂账见 _p15EvalScripts）
    // 刀k342：safe===false 前置门（positional safe 变体永不执行——parser-options
    // 页 did_run === policy && !safe 因子）＋ viaPolicy 旗标（政策单门，见
    // _p15RunScriptsOn 刀k342 分支注释）。
    // 刀k433（wptfyi-dom）：连接门维持单臂——解章/TT 章已前移 step 5.5；断连
    // 容器此处不执行，连接时点插入臂经 _zwScriptMaybeStartDynamic 启动
    // （inline 与外链同面；run-once 表互斥防重复触发——step 6 插入时点
    // s111 钩与 step 7 双呼由 already-started 置位序收敛）。
    // https://github.com/whatwg/html/pull/12495
    if (!isTplContents && safe === false
        && _p15RunScriptsOn(options, processed, safe, _pr.viaPolicy)
        && _p15Connected(container)) {
      _p15EvalScripts(_collectScripts(kids));
    }
  };

  // stream 面（语料可见门 + 写入体）：
  //   1. parser options（同 _posHtml 次序 1——先于一切层级/TT 判定）。
  //   2. TT 门（仅 Unsafe）：无 default policy → TypeError；policy 缺
  //     createParserOptions → TypeError（no-policy/no-createParserOptions 页
  //     assert_throws_js(TypeError) 矩阵——Unsafe 流要求 parser-options 能力策略）。
  //   3. sanitizer 配置校验：resolveOptions 构造 Sanitizer(config)（无效配置抛，
  //     流不创建——sanitizer 页 10 案，safe/Unsafe 双变体）。
  //   4. 层级门（before/after/replaceWith 父 null 静默、Document/fragment HRE——
  //     与 _posHtml 次序 3 同制）。
  //   5. 流构造（写入体，语料语义锚 stream-html.html / stream-positional.html /
  //     stream-html-run-scripts-option.html / stream-html-sanitizer.html）：
  //     - write(chunk)：String(chunk) 强转（Symbol → TypeError → write promise
  //       拒绝——「writing a Symbol」案）；buffer 追加后增量冲刷（未完标签 +
  //       RAWTEXT 未闭元素尾持留——「partial script 三写」案）。
  //     - 逐冲刷：inert 解析（统一底座）→ 消毒（options.sanitizer）→ 插入位 →
  //       脚本执行（批次本地；runScripts 有效性 + 连接性门——语料
  //       stream-html-unsafe 三写案 `</script>` 补全冲刷即执行；safe 门关 =
  //       「should not execute scripts when connected」案）。
  //     - abort：回滚本流已插节点（「Aborting」案——内容清空）。
  //     - ReplaceWith：写体落 receiver 本体，close 时 receiver 被自身子替换
  //      （语料 create_stream 的 placeholder 形态；stream-positional 页终态断言）。
  // FIXME(spec-gap): RAWTEXT 尾持已覆盖开标签粒度（script/style/textarea/title
  // 未闭开标签 → 整元素滞留，语料三写 script 案实证）；残面 = 同标签多次开关的
  // lastIndexOf 归属（<script>a</script><script 未闭 → 正确持第二段）与 RAWTEXT
  // 文本内字面 '</script' 转义域，随 stream 深面（defer-async-script/
  // with-declarative-shadow-root 尾簇）补章。
  var _posStream = function (self, pos, options, safe) {
    // 刀k342 sink 名（同 _posHtml 矩阵；stream 方法名前缀 'stream'）：
    // stream/streamAppend/streamPrepend → Element|ShadowRoot；streamBefore/
    // streamAfter/streamReplaceWith → Node（order 页 recorded_sink 断言面）。
    var _capS = pos === 'html' ? '' : pos.charAt(0).toUpperCase() + pos.slice(1);
    var _mBaseS = 'stream' + _capS + 'HTML' + (safe ? '' : 'Unsafe');
    var _sinkIfaceS = 'Element';
    if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
      _sinkIfaceS = 'Node';
    } else {
      try {
        if (self != null && self.nodeType === 11 && self.host != null) _sinkIfaceS = 'ShadowRoot';
      } catch (_eSiS) {}
    }
    var _sinkNameS = _sinkIfaceS + ' ' + _mBaseS;
    // 1. parser options（先于层级门——order 页「checks createParserOptions
    // before hierarchy checks」矩阵，含回调内 detach/insert mutation 案）
    // 刀k346（wptfyi-dom）：补传 safe——刀k342 给 _processOptions 加
    // `safe !== false` 早退后，stream 调用点漏传第三参 → 政策通道对全部
    // stream* 方法死（默认政策 createParserOptions 不再被咨询），runScripts-off
    // 页 12 案 did_run=true、with-trusted-types sanitizer/error-in-policy/
    // createParserOptions-order 页整页摆红（电池 A/B 定谳）。positional 调用点
    // 本就传 safe——两族语义对齐。
    var _prS = _processOptions(options, _sinkNameS, safe);
    var processed = _prS.options;
    // 2. TT 门（仅 Unsafe；stream 无 html 实参——只验 default policy 存在性与
    // createParserOptions 能力）
    if (safe === false) {
      // 刀k403：TT 态按**接收者 node document** 判（TT 门域＝receiver 的 node
      // document——adoptNode 后随接收文档走，主文档 enforcement 不外溢无 TT
      // 帧文档＝目标页循环 2 根因）。ShadowRoot（nodeType 11）ownerDocument
      // 引擎形态恒空 → host 反查；其余走 self.ownerDocument；doc 缺席回落
      // 全局判＝旧行为恒等（__zwTtEnforcedFor(null) 内部同回落）。
      var _docR403 = null;
      try {
        if (self != null && self.nodeType === 11 && self.host != null) _docR403 = self.host.ownerDocument || null;
        else if (self != null) _docR403 = self.ownerDocument || null;
      } catch (_eDocR403) { _docR403 = null; }
      var enforcedS = (typeof globalThis.__zwTtEnforcedFor === 'function')
        ? globalThis.__zwTtEnforcedFor(_docR403)
        : (typeof globalThis.__zwTtEnforced === 'function' && globalThis.__zwTtEnforced());
      if (enforcedS) {
        var ttS = globalThis.trustedTypes;
        var defS = (ttS && ttS.defaultPolicy) || null;
        if (!defS) {
          throw new TypeError("Failed to execute '" + _mBaseS + "' on 'Element': This document requires 'TrustedHTML' assignment.");
        }
        if (typeof defS.createParserOptions !== 'function') {
          throw new TypeError("Failed to execute '" + _mBaseS + "' on 'Element': The default policy does not define createParserOptions.");
        }
      }
    }
    // 刀k351 script-safe 门（stream 族——stream-html-script-safe 页 36F 整页）：
    // 接收者（容器族 html/append/prepend）或接收者父（位置族 before/after/
    // replaceWith，k342 ChildNode 面同制——script 接收者＋非脚本父须正常落位，
    // 门域不扩大）是 script 元素 → **NotSupportedError**。与 k342 非 stream 面
    //（_posHtml 静默 no-op）不同域：streaming methods spec 面 script 目标显式抛，
    // safe 与 Unsafe 变体同门（页矩阵 12 方法 × HTML/SVG script 全钉，B1/B2
    // 零实参形态）。判面复用 _k342ScriptFace（localName 'script' 前缀容差＋ns
    // 域收窄 HTML/SVG/null——自定义 ns 'script' 形不属门域）。
    // **位次＝步骤 2 之后、层级/sanitizer 校验之前**：序两钉——
    //   ① script-safe 页 B4「before validating sanitizer config」；
    //   ② all-stream-methods-with-trusted-types-no-policy 页 3 案「Unsafe 变体
    //     TT TypeError 先于 NotSupportedError」（TT enforced＋无 default policy
    //     时步骤 2 TypeError 先杀；门在其后）。
    // 首刀门置步骤 1 前＝②案 38P→35P/3F 证伪后移位（zwpt-K351 a16… 前缀序废）。
    // 抛前零状态零变异——children 保持三断言恒过。
    // https://html.spec.whatwg.org/#html-streaming-methods
    var _tgtK351 = self;
    if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
      try { _tgtK351 = self.parentNode; } catch (_eP351) { _tgtK351 = null; }
    }
    if (_k342ScriptFace(_tgtK351)) {
      throw new (globalThis.DOMException || Error)(
        "Failed to execute '" + _mBaseS + "' on '" + _sinkIfaceS
        + "': Streaming into a script element is not supported.",
        'NotSupportedError');
    }
    // 3. 层级门 + 插入位路由（刀k342 序修正：层级门先于 sanitizer 配置校验——
    // stream-positional 页「throws HierarchyRequestError before validating the
    // sanitizer config」矩阵：fragment 父 + 无效 sanitizer 配置须 HRE 而非配置
    // TypeError；pos1 判读定谳旧序反置。语料 create_stream：Before 接收者即
    // ref——插 ref 前；After 接收者 = ref.previousSibling——插其后＝ref 前；
    // ReplaceWith 接收者为占位元素——写体落占位、close 占位被子替换；
    // Append/Prepend/html 容器 = receiver 本体，模板元素路由 contents 同 _posHtml）。
    var containerS = self;
    var refS = null;           // before 位锚（逐冲刷插其前）
    var afterModeS = false;    // after 位开关
    var afterRefS = null;      // after 位锚（创建时快照 self.nextSibling——逐冲刷插
                               // 其前保写序；null = 尾插）
    var replaceWrapS = false;  // replaceWith：写体落 self，close 拆壳
    var rwRemovePendS = false; // replaceWith 元素臂：接收者移除挂起（配置校验后执行）
    var isTplContentsS = false;
    if (pos === 'before' || pos === 'after' || pos === 'replaceWith') {
      var parentS = null;
      try { parentS = self.parentNode; } catch (_eP2) { parentS = null; }
      // 刀k342：无父 → **创建时 HRE**（stream-positional 页 parentless 案 +
      // order 页 detached CharacterData 案 assert_throws_dom——非 stream 面的
      // 静默 undefined 形；流无目标位即非法创建）。
      if (parentS == null) throw _hierEx(_mBaseS);
      if (!_hierOk(parentS)) {
        throw _hierEx(_mBaseS);
      }
      // 刀k342 元素父 HRE 门（与 _posHtml 同矩阵：template 元素作父 HRE——
      // contents 子经反链 plainParent 读视图本体不走本分支；html 元素作父 HRE）。
      if (parentS.nodeType === 1) {
        if (_isTemplate(parentS)) {
          throw _hierEx(_mBaseS);
        } else {
          var _pTagS = '';
          try { _pTagS = String(parentS.localName || parentS.tagName || '').toLowerCase(); } catch (_ePtS) {}
          if (_pTagS === 'html') throw _hierEx(_mBaseS);
          containerS = parentS;
        }
      } else {
        containerS = parentS;
      }
      if (pos === 'before') refS = self;
      else if (pos === 'after') {
        afterModeS = true;
        try { afterRefS = self.nextSibling || null; } catch (_eNsS) { afterRefS = null; }
      } else {
        // replaceWith：语料 create_stream 形为占位元素（insertBefore 占位, ref
        // 后流挂占位）。切片 8 补（sanitizer-safe 全量跑红 4 案实证）：receiver
        // 为 Comment/Text（`Comment/Text.streamReplaceWithHTML` 直挂形态）不能
        // 承载子——铸真占位壳插 receiver 前位，写体落壳、close 拆壳提升并移除
        // receiver（壳即占位接收者，ReplaceWith 语义=内容替换目标）。
        // 刀k355 统一模型（corpus 13 行注释＋782-784 注释钉形：ReplaceWith 插
        // 入点＝ref_node 前位）：**参考子 rwNextS＝移除前 self.nextSibling**
        //（create_stream 占位形＝ref_node 本尊——内容插 ref 前＝占位原位；
        // 直调尾子形＝null → append 域，后加兄弟在前）。元素接收者**call 即
        // 移除**（insertion-logic「the node is removed when the method is
        // called」案 parentNode null 断言）→ 内容**直落创建时父**（旧子随接
        // 收者移除一并消失＝整体替换语义），插入走既有 refS 臂（containerS=
        // parentS＋refS=rwNextS），无占位壳无拆壳（replaceWrap=false）。
        // 移除必须后置于参考子读数（移除后读恒 null＝位移拒绝 12 案失锚）。
        // 执行点再后置至配置校验后（rwRemovePendS）：spec 步序＝层级门 → 配置
        // 校验 → 接收者移除，移除先于校验＝无效配置 TypeError 时接收者已被摘
        // 除（「the node is not removed」断言红）。
        containerS = self;
        var rwWrapS = null;
        var rwNextS = null;
        try { rwNextS = self.nextSibling || null; } catch (_eRwN) { rwNextS = null; }
        if (self.nodeType !== 1) {
          replaceWrapS = true;
          try {
            rwWrapS = self.ownerDocument.createElement('div');
            parentS.insertBefore(rwWrapS, self);
            containerS = rwWrapS;
          } catch (_eRwPh) { rwWrapS = null; containerS = self; }
        } else {
          containerS = parentS;
          refS = rwNextS;
          rwRemovePendS = true;
        }
      }
    } else {
      // 刀k342：html/append/prepend 的唯一层级门 = receiver 为 html 元素 → HRE
      //（order 页「Append and Prepend only have a hierarchy check for the html
      // element」+ methods 页 appendHTML 双案同制）。
      var _selfTagS = '';
      try { _selfTagS = String(self.localName || self.tagName || '').toLowerCase(); } catch (_eStS) {}
      if (self != null && self.nodeType === 1 && _selfTagS === 'html') throw _hierEx(_mBaseS);
      if (_isTemplate(self)) {
        try {
          var tplCS = self.content;
          if (tplCS) containerS = tplCS;
        } catch (_eCS) {}
      }
    }
    try { isTplContentsS = containerS != null && containerS.__zwTplContents === true; } catch (_eTcS) { isTplContentsS = false; }
    // 4. sanitizer 配置校验（无效配置抛 → 流不创建；在层级门**之后**——
    // 「throws HierarchyRequestError before validating the sanitizer config」序）；
    // 实例创建时快照。
    var bridgeS = globalThis.__zwSanBridge || null;
    var resolveS = bridgeS ? bridgeS.resolveOptions : null;
    var sanSnapS = null;
    if (typeof resolveS === 'function') {
      var sanConfigS = (processed && typeof processed === 'object') ? processed.sanitizer : undefined;
      sanSnapS = resolveS({ sanitizer: sanConfigS }, safe !== false);
      // config 快照语义：the sanitizer is snapshotted at stream creation——
      // resolve 对 Sanitizer 实例是透传（part13 resolveOptions instanceof 臂），
      // 流期间调用方 removeElement/allowElement 变异不得影响已建流
      //（stream-html-sanitizer「mutating the sanitizer while streaming」12 案）。
      // 实例形态 get() 平面配置重建（canon 构造期深拷贝零泄漏）；dict 形态
      // 构造期已 canon 拷贝，不属调用方可变异面。
      // https://wicg.github.io/declarative-partial-updates/
      if (sanSnapS != null && sanConfigS != null && sanSnapS === sanConfigS &&
          typeof sanSnapS.get === 'function' && typeof globalThis.Sanitizer === 'function') {
        try { sanSnapS = new globalThis.Sanitizer(sanSnapS.get()); } catch (_eSanSnap) {}
      }
    }
    // k355 序修正：replaceWith 元素接收者移除执行点——后置于 sanitizer 配置
    // 校验之后（spec 步序＝层级门 → 配置校验 → 接收者移除），仍在 call 同步
    // 域（先于锚快照/首冲刷/任何写）→ insertion-logic call-time
    // `parentNode === null` 断言与位移拒绝 12 案锚面保形。
    if (rwRemovePendS) {
      try { parentS.removeChild(self); } catch (_eRwRm) {}
    }
    // 锚定校验（切片 8：stream-insertion-logic reject 族——「ref node is removed /
    // no longer child of the same parent」12 案：ref 摘除或换父后 write 须拒
    // HierarchyRequestError，插入点失效即拒绝、内容不落位）。锚 = 创建时快照：
    // before 锚接收者自身（receiver 即 ref）；replaceWith 锚创建时 self.next
    // Sibling（语料占位后邻 = ref 形——占位自身未动而 ref 离位，须按后邻锚定）；
    // prepend 锚创建时 container.firstChild；after 锚接收者自身离位（语料无
    // after reject 断言面，随 spec 插入点随接收者）。逐写校验在 sink write，
    // 失效返 rejected promise（流 error）。
    var _p15AnchorDead = null;
    if (pos === 'before') {
      // 模板路由同态（containerS = parentS.content 视图，ref.parentNode 引擎
      // 侧读模板元素自身——K160 探针实证 pnNodeType=1/pnIsTplView=false）：
      // 对创建时父 parentS 同样视为存活，否则模板 content 流逐写全拒
      //（语料 streamBeforeHTML on child of HTMLTemplateElement 2F 根因）。
      // 非模板路由 containerS === parentS，附加判定零变化。
      // 刀k377（wptfyi-dom）：位移同步真源补查——容器 childNodes 同步视图成员
      // 身份扫描（创建时基线门）。stale 槽形：流物化近邻落位给 refS 盖
      // `_zwSelPendingParent` 槽（parentHandle 形），s325 清槽门只清 parentSel
      // 形 → 页面 remove() 后 refS.parentNode 恒读旧挂点（probe3 实证 refpn=ph
      // 稳态、树已删）→ 位检不出位移 → close 误 fulfilled、defer 照跑、
      // after-removal 照落（stream-html-parser-blocking-script 子测 A）。视图
      // 成员同步 splice（probe3 实证：活 inV=1、移除后同刻 inV=0），身份比较
      // 不依赖 `__zwSelector`/`__zwHandle`——流物化 mock（innerHTML 产物）两章
      // 全缺（sel=none/h=none 实证），`__zwPa2RemovedTables` 标记表按 sel 键查
      // 对此形不可达（章在页面新铸 facade 上，锚 facade 无章可查）。
      // `containerS.contains(refS)` 亦不可用：_zwNodeContains 沿
      // other.parentNode 上行，stale 槽链直抵 containerS 恒真。基线门：创建时
      // refS 不在视图＝视图身份扫描不可信面（wired facade 重包裹/模板 contents
      // 路由视图语义待证），回落 pn 检原行为零变化；基线在视图而成员离席＝
      // 位移/moved-out 真信号（adopt 案与 pn 检双证合流）。活锚基线在视图→
      // 扫描零误伤——stream-insertion-logic 写拒族 12 案与 pending-text 案不翻。
      // 链尾件契约（本文件头形制注）只走 globalThis 面。
      var anchorInVBaseK = (function () {
        try {
          var kidsB = containerS.childNodes;
          var nB = kidsB ? kidsB.length : 0;
          for (var viB = 0; viB < nB; viB++) { if (kidsB[viB] === refS) return true; }
        } catch (_eVvB) {}
        return false;
      })();
      _p15AnchorDead = function () {
        try {
          var pnB = refS.parentNode;
          if (pnB !== containerS && pnB !== parentS) return true;
          if (!anchorInVBaseK) return false;
          var kidsK = containerS.childNodes;
          var nK = kidsK ? kidsK.length : 0;
          for (var viK = 0; viK < nK; viK++) { if (kidsK[viK] === refS) return false; }
          return true;
        } catch (_eAbB) { return true; }
      };
    } else if (pos === 'replaceWith') {
      // k355 重锚（双缺口根修）：①参考子改路由块**移除前**捕获的 rwNextS
      //（旧在本块读 self.nextSibling＝元素臂已移除后 → 恒 null＝位移拒绝
      // 12 案失锚）；②元素臂接收者 call 即移除 → self.parentNode 恒 null——
      // 旧首判（self 离父即死）＝每写必拒 mass P2F 根因（中间态 solo
      // 106P/47F 实证）。锚形：元素臂（replaceWrap=false）＝rwRefS 单判
      //（离创建时父 → 死；null＝append 域恒活——直调尾子形无 reject 面）；
      // Comment/Text 壳臂接收者驻父至 close → 保 self 判＋rwRefS 双判保形。
      var rwRefS = rwNextS;
      // 锚父 = 创建时 parentS（非 containerS——Comment/Text 壳臂容器已改壳，
      // ref/self 的 parentNode 判定必须对创建时父）。
      var rwParentS = parentS;
      _p15AnchorDead = function () {
        if (replaceWrapS) {
          try { if (self.parentNode !== rwParentS) return true; } catch (_eAbR2) { return true; }
        }
        if (!rwRefS) return false;
        try { return rwRefS.parentNode !== rwParentS; } catch (_eAbR3) { return true; }
      };
    } else if (pos === 'prepend') {
      var ppFirstS = null;
      try { ppFirstS = containerS.firstChild || null; } catch (_eAbP) { ppFirstS = null; }
      // 刀k552（wptfyi-html）：k377 同款视图成员基线门——跨族身份失配根修。
      // 同一树节点在 mock 世界并存双族稳定 JS 包装（body getter 臂与 parentNode
      // trap 臂各自物化，无 `__zwSelector`/`__zwHandle` 章），旧形
      // `ppFirstS.parentNode !== containerS` 跨族比较恒真 → 恒判锚死 → write
      // 拒 HRE（stream-head-scope 前置拒绝 2F 根因）。视图成员身份扫描
      //（ppFirstS 恒出自 containerS.firstChild，与 containerS.childNodes 同族
      // 自洽）不依赖章键；基线门保形：创建时首子不在视图＝扫描不可信面，回落
      // 旧 pn 检零变化。活锚基线在视图 → 扫描零误伤（首子流中被移除＝成员
      // 离席真信号，写拒族既有绿面语义保持）。
      // https://html.spec.whatwg.org/#html-streaming-methods
      var anchorInVBaseP = (function () {
        try {
          var kidsP = containerS.childNodes;
          var nP = kidsP ? kidsP.length : 0;
          for (var viP = 0; viP < nP; viP++) { if (kidsP[viP] === ppFirstS) return true; }
        } catch (_eVvP) {}
        return false;
      })();
      _p15AnchorDead = function () {
        if (!ppFirstS) return false;
        try {
          if (anchorInVBaseP) {
            var kidsK = containerS.childNodes;
            var nK = kidsK ? kidsK.length : 0;
            for (var viK = 0; viK < nK; viK++) { if (kidsK[viK] === ppFirstS) return false; }
            return true;
          }
          return ppFirstS.parentNode !== containerS;
        } catch (_eAbP2) { return true; }
      };
    } else if (pos === 'after') {
      // 同 before 模板路由同态（containerS = content 视图 vs self.parentNode =
      // 模板元素）——语料 streamAfterHTML on child of HTMLTemplateElement 2F 根因。
      // 刀k352 扩邻位面：语料 create_stream After 接收者 = ref.previousSibling
      //（无前邻铸 <i> 补位）——被拔/挪走的 ref 是接收者**后邻**（afterRefS
      // 创建时快照同源，见上方路由），非接收者自身；旧锚只判 self.parentNode
      // 对「ref node is removed / no longer child / ShadowRoot removed」6 案
      // 恒活＝写不拒（stream-insertion-logic 页 A 族 6F 根因）。邻位判定与
      // 接收者判定同豁免形（containerS/parentS 双活——模板路由同态对邻位
      // 引擎侧 parentNode 读同源）；replaceWith 邻位锚同章
      //（rwRefS = self.nextSibling）。
      _p15AnchorDead = function () {
        try {
          var pnA = self.parentNode;
          if (pnA !== containerS && pnA !== parentS) return true;
        } catch (_eAbA) { return true; }
        if (!afterRefS) return false;
        try {
          var pnA2 = afterRefS.parentNode;
          return pnA2 !== containerS && pnA2 !== parentS;
        } catch (_eAbA2) { return true; }
      };
    }
    // streamHTML 清容（创建即清；同容器活流计数豁免——WeakMap 键容 proxy/mock
    // 双形态；无 WeakMap 退化为每次清，语料 Interleaved 案降级）。
    if (pos === 'html') {
      var doClearS = true;
      if (typeof globalThis.WeakMap === 'function') {
        try {
          if (!globalThis.__zwPosStreamCount) globalThis.__zwPosStreamCount = new globalThis.WeakMap();
          var cntS = globalThis.__zwPosStreamCount.get(containerS) || 0;
          doClearS = cntS === 0;
          globalThis.__zwPosStreamCount.set(containerS, cntS + 1);
        } catch (_eCnt) { doClearS = true; }
      }
      // 刀k593：容器级流策略钉面——DPU template src 消费臂（part15c）沿祖先
      // 链查本表继承外层流消毒上下文（sanitize-nested#1「unsafe inside
      // streamHTML inherits the safe sanitizer」判据）。close/abort 不删：消费
      // 落地晚于 close（writer.close() await 后 fetch 才落）；WeakMap 随容器
      // 回收。rs 只记 caller runScripts 显式真（非流自体执行权威——消费面是
      // fragment parse，无显式 runScripts 不执行＝sanitize-unsafe#2
      // 「keeps but does not run」判据；runScripts:true 流不钉＝attr 语义保持，
      // sanitize-unsafe#3 在案绿）。san＝创建时快照实例（快照语义同 st.san）。
      try {
        if (typeof globalThis.WeakMap === 'function') {
          if (!globalThis.__zwPosStreamPolMap) globalThis.__zwPosStreamPolMap = new globalThis.WeakMap();
          globalThis.__zwPosStreamPolMap.set(containerS, {
            safe: safe === true,
            rs: (_prS.viaPolicy === true)
              ? !!(processed && typeof processed === 'object' && processed.runScripts === true)
              : !!(options && typeof options === 'object' && options.runScripts === true),
            san: sanSnapS || null
          });
        }
      } catch (_eK593Pol) {}
      if (doClearS) {
        try { while (containerS.firstChild) containerS.removeChild(containerS.firstChild); } catch (_eClr) {}
        // 刀k384（wptfyi-dom）：template 接收者宿主侧清容——流容器路由到 contents
        // 视图（上方分流臂）后 containerS≠self，宿主 light 子（innerHTML 预置
        // 解析物＝本地文本视图；appendChild 预置＝registry 列）不经本清容臂残留，
        // 宿主 childNodes 融合读双现（unsafe 页 template 案「nothing is inserted
        // into the template itself」expected 0 got 2）。快照＋parentNode 守卫有界
        // 循环——removeChild 漏某域时残留在 solo 探针显影而非死循环。
        // https://html.spec.whatwg.org/#html-streaming-methods
        if (containerS !== self && _isTemplate(self)) {
          try {
            var _tplHkS = self.childNodes;
            var _tplSnapS = [];
            for (var _tplHiS = 0; _tplHiS < _tplHkS.length; _tplHiS++) {
              if (_tplHkS[_tplHiS]) _tplSnapS.push(_tplHkS[_tplHiS]);
            }
            for (var _tplHjS = 0; _tplHjS < _tplSnapS.length; _tplHjS++) {
              var _tplKidS = _tplSnapS[_tplHjS];
              try {
                if (_tplKidS.parentNode === self) self.removeChild(_tplKidS);
              } catch (_eClrT2) {}
            }
          } catch (_eClrT) {}
        }
      }
    }
    // 5. 流构造（写入体）
    if (typeof globalThis.WritableStream !== 'function') return undefined;
    var stateS = {
      buffer: '',
      inserted: [],      // 本流已落位顶层节点（abort 回滚 + close 脚本收集域）
      lastIns: null,     // prepend 位末写锚（保写序——插上一批末节点之后）
      closed: false,
      self: self, container: containerS, safe: safe,
      options: options, processed: processed, isTplContents: isTplContentsS,
      viaPolicy: _prS.viaPolicy, // _k460s2Avp：政策通道旗转存（执行门第 4 参消费）
      replaceWrap: replaceWrapS,
      wrap: rwWrapS,     // replaceWith 铸占位（Comment/Text 壳臂；null=元素
                         // 直落形——k355 统一模型无壳无拆壳）
      san: sanSnapS,     // 创建时快照实例（config 快照语义；null=无桥域）
      // k358（wptfyi-dom）会话重放面：
      session: 0,        // 流式解析会话 sid（0=未创建；close/abort 即回收）
      liveMap: {},       // fid → 已物化活节点（op 流 p/f 交叉引用键）
      redirectMap: {},   // fid → unwrap 判读后的子级并位指令 {p, f}（消毒面）
      stylePends: [],    // 开元素期 style 活节点（sheet 门旗挂载域；pop/close/abort 解旗）
      pendStash: {},     // fid → 整装 stash 记录（script/template——文本/contents
                         // 先入 mock 后插注册，R368 盖章/R51c 展开消费完整子树形）
      pendOrder: [],     // stash 根 fid 队列（pop 整装物化按 token 序保序）
      // k369（wptfyi-dom）外链阻塞链态：
      parsing: false,    // op 走查窗重入门（内联脚本求值中嵌套 write 只累积）
      blocked: null,     // 在飞外链阻塞脚本 {gate}（write 只累积；cb resume）
      closePend: false,  // blocked 期 close 挂起（resume drain 完成后走终局）
      closeGate: null,   // 刀k371：close-promise gate 句柄（blocked 期 close 的 settle 域）
      abortSeen: false,  // 中止/写拒已判（resume cb no-op 防 buffer 复活）
      drainPend: false,  // 重入窗内嵌套 write 待 drain 标
      deferQueue: [],    // defer 外链元素（close 终局 task 串行执行域）
      // 刀k461b（wptfyi-dom）：流开启时容器所属文档（下方赋值）——parser
      // document／intended document 固定于流开启时点（flushStashS 执行门消费，
      // marker _k461b）。
      docAtOpen: null,
    };
    // 刀k461b（wptfyi-dom）_k461b：intended document 捕获——流式方法 parser
    // document 固定于流开启时点（方法调用时容器所属文档）。parser-inserted
    // script 的 intended document 随 parser 不随元素移动；目标中途移入他文档后
    // 物化产物 node document（随插入容器文档）与 intended 分叉，
    // prepare-the-script-element 于 intended ≠ node document 早退＝不执行
    //（flushStashS 执行门消费）。
    // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
    try {
      stateS.docAtOpen = (containerS && containerS.ownerDocument)
        ? containerS.ownerDocument : null;
    } catch (_eDocOpen461b) { stateS.docAtOpen = null; }
    // k369：shadow 容器判定（shadow 容器流内联臂跳 currentScript 栈窗——F6 案
    // shadow 内 currentScript 恒 null）。
    var inShadowS = false;
    try {
      inShadowS = !!(containerS && containerS.nodeType === 11
        && containerS.host != null);
    } catch (_eShS) { inShadowS = false; }
    // k358 C6 sheet 门旗（style 开元素期挂、pop/close/abort 三路解）——expando
    // ＋handle 键全局表双写（part04 sheet getter 跨 proxy 读：sel expando 直读
    // ＋globalThis.__zwP15SheetPendH[handle] 契约域读；IIFE 单元边界只走
    // globalThis 契约）。
    var _p15SheetFlagSet = function (nodeF, onF) {
      try { if (nodeF) nodeF.__zwP15SheetPending = onF ? true : false; } catch (_eSf1) {}
      try {
        if (!globalThis.__zwP15SheetPendH) globalThis.__zwP15SheetPendH = {};
        var hF = null;
        try { hF = nodeF && nodeF.__zwHandle; } catch (_eSf2) { hF = null; }
        if (hF != null) {
          if (onF) globalThis.__zwP15SheetPendH[hF] = true;
          else delete globalThis.__zwP15SheetPendH[hF];
        }
      } catch (_eSf3) {}
    };
    // 逐冲刷（k358 会话重放重构）：持久解析会话（html5ever 跨 write 持活——
    // chunk 界仅 tokenizer 输入事件，开元素栈/foster 上下文/文本合并/RAWTEXT/
    // quirks 天然跨批）feed chunk → 增量 op 流 → 逐 op 管线：锚复校 → 落位解析
    //（foster f / unwrap redirect / 根位次锚）→ script/template pop 整装物化 →
    // 消毒判读 → 物化 → 插入 → 记账。旧逐批全新解析（每批即 EOF——
    // stream-fragment-context C1-C6 族 17F 勘根）整体替换；shim 侧残余持留仅
    // script 执行时序（`<script` 未闭滞留 buffer，整 span 同 feed 才 pop）。
    // spec: https://html.spec.whatwg.org/multipage/parsing.html（chunk 边界非 EOF）
    // 刀k369（wptfyi-dom）：外链 parser-blocking script 截断扫描——buffer 内首个
    // 「完整开闭且带非空 src 且无 defer 且无 async 且 type essence 非 module」
    // 的 script 元素，返回其 `</script>` 闭标签 `>` 后索引（无则 -1）。
    // defer/async/空 src/内联/module 不阻塞（spec defer 非 parser-blocking——D4
    // 案 defer 先于 blocking script 同 chunk，截断须跳过 defer 元素；刀k435：
    // async 不阻塞解析、module src/inline 均 defer 语义入 defer 队——截断扫描
    // 同步豁免，probe zz-k435-realasync 定谳：不豁免时 async src 后同 write 全
    // 部滞留 buffer 至 resume 窗）。
    // 属性域扫描与既有 k358 持留逻辑同原始级（indexOf 朴素扫描——语料属性值无
    // '>' 案面，FIXME: 引号内 '>' 随 tokenizer 深项刀位）。
    // https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inhead
    var _p15BlockingScriptEnd = function (low) {
      var ixS = 0;
      while (ixS < low.length) {
        var opS = low.indexOf('<script', ixS);
        if (opS < 0) return -1;
        var naS = low.charAt(opS + 7);
        if (naS && /[a-z0-9]/.test(naS)) { ixS = opS + 7; continue; }
        var gtS = low.indexOf('>', opS);
        if (gtS < 0) return -1;
        var openS = low.slice(opS, gtS + 1);
        var mS = openS.match(/src\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
        var srcS = mS ? (mS[1] != null ? mS[1] : (mS[2] != null ? mS[2] : mS[3])) : '';
        var deferS = /\sdefer[\s=/>]/i.test(openS);
        // 刀k435：async 属性豁免＋type essence module 豁免（去首尾 ASCII 空白
        // 小写——与分类臂 essence 同口径）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        var asyncS = /\sasync[\s=/>]/i.test(openS);
        var tmS = openS.match(/\stype\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
        var essS = tmS ? ((tmS[1] != null ? tmS[1] : (tmS[2] != null ? tmS[2] : tmS[3])) || '')
          .replace(/^[\t\n\x0C\r ]+|[\t\n\x0C\r ]+$/g, '').toLowerCase() : '';
        if (srcS !== '' && !deferS && !asyncS && essS !== 'module') {
          var clS = low.indexOf('</script', gtS);
          if (clS < 0) return -1;
          var cgtS = low.indexOf('>', clS);
          if (cgtS < 0) return -1;
          return cgtS + 1;
        }
        ixS = gtS + 1;
      }
      return -1;
    };
    // 刀k535（wptfyi-html）：流域树写代际 bump。流域插树（placeNodeS 落位、
    // flushStashS 物化、k476 区域清扫、k438TplForPatchS finalize）不经 part04
    // 变异记账管道（XPathDocRev/applyGeneration/ParentLinkGen/pendingAdded/
    // pendingRemoved 五元全盲）——流窗内已建 live childNodes 视图持旧，DPU
    // marker 走查 miss＝template-for 20 漂移脸根因。本 flush 内每个树写步
    // （procOpS/flushStashesS/close 终局环）后 bump 一次，R140 快照把该代际
    // 入元，步后任何视图读强制重建（恢复 pre-4987 逐读重建语义，仅限流变更
    // 窗；流外零 bump）。纯计数器自增可忽略；多余 bump 仅令下次读重建，无
    // 正确性风险。
    var _p15ViewBump = function () {
      globalThis.__zwStreamTreeGen = ((globalThis.__zwStreamTreeGen | 0) + 1) | 0;
    };
    var _p15Flush = function (st, isClose) {
      var buf = st.buffer;
      if (!buf && !isClose) return;
      // 刀k369：blocked 期（外链阻塞脚本在飞）与 flush 重入窗（内联脚本求值中
      // 嵌套 write——D3 案）只累积不冲刷；resume/close 尾走显式 drain（k354 锚
      // 判读域不变）。
      if (!isClose && (st.blocked || st.parsing)) return;
      var cut = buf ? buf.length : 0;
      if (!isClose && buf) {
        var lt = buf.lastIndexOf('<');
        if (lt >= 0 && buf.indexOf('>', lt) < 0) cut = lt;
        // k358 持留收窄 script-only（执行时序面——spec script data 状态缓冲，
        // 语料 stream-html-unsafe 三写案；style/textarea/title 跨 chunk 由会话
        // tokenizer 状态自持。开标签自身未完（无 '>'）更早持留）。
        // https://html.spec.whatwg.org/multipage/parsing.html#script-data-state
        var bufLow = buf.toLowerCase();
        var openRt = bufLow.lastIndexOf('<script');
        if (openRt >= 0) {
          var afterRt = bufLow.charAt(openRt + 7);
          if (!(afterRt && /[a-z0-9]/.test(afterRt))) {
            var gtRt = bufLow.indexOf('>', openRt);
            if (gtRt < 0) { if (openRt < cut) cut = openRt; }
            else if (bufLow.indexOf('</script', gtRt) < 0 && openRt < cut) cut = openRt;
          }
        }
        // k369：首个完整外链阻塞 script 处截断——script 前内容本冲刷落位、
        // script 元素物化即 blocked（kick 取回链），尾段滞留 buffer 至 resume
        //（write() 不等阻塞脚本——D1 案；resume 后按 buffer 序续解析——D2 案序）。
        var extEndK = _p15BlockingScriptEnd(bufLow);
        if (extEndK >= 0 && extEndK < cut) cut = extEndK;
      }
      if (!isClose && cut <= 0) return;
      var head = buf ? buf.slice(0, cut) : '';
      st.buffer = buf ? buf.slice(cut) : '';
      // 会话惰性创建（首次冲刷——context 解析同 _zwFragmentAddedUnsafe：ns 自
      // handle、shadow/mock 兜 body；inert 旗恒 false；quirks 自 context 文档
      // compatMode 传播——C5）。
      if (!st.session) {
        var hostHandleS = null;
        try { hostHandleS = (st.container && st.container.__zwHandle != null) ? st.container.__zwHandle : null; } catch (_eHdS) { hostHandleS = null; }
        var ctxPairS = null;
        try { ctxPairS = (globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.streamCtx === 'function') ? globalThis.__zwSanBridge.streamCtx(hostHandleS) : null; } catch (_eSctxS) { ctxPairS = null; }
        var ctxNsS = (ctxPairS && ctxPairS[0]) ? ctxPairS[0] : 'http://www.w3.org/1999/xhtml';
        var ctxTagS = (ctxPairS && typeof ctxPairS[1] === 'string' && ctxPairS[1]) ? ctxPairS[1] : 'body';
        var quirksS = false;
        try { quirksS = !!(st.container && st.container.ownerDocument && st.container.ownerDocument.compatMode === 'BackCompat'); } catch (_eQkS) { quirksS = false; }
        try { st.session = globalThis.__zw_html_stream_create(ctxNsS, ctxTagS, '0', quirksS ? '1' : '0'); } catch (_eSessS) { st.session = 0; }
        if (!st.session) return;
      }
      // feed ＋（close 时）EOF 终轮——双 payload ops 顺序合并（close tail ops
      // ＝finish 弹栈/RAWTEXT 收尾节点，token 序恒在 feed ops 后），pop 清单并集。
      var opsS = [];
      var popsS = {};
      var popArrS = [];
      var parsePayS = function (payS) {
        if (!payS) return;
        var pjS = null;
        try { pjS = JSON.parse(payS); } catch (_ePayS) { pjS = null; }
        if (!pjS) return;
        if (pjS.ops && pjS.ops.length) for (var piS = 0; piS < pjS.ops.length; piS++) opsS.push(pjS.ops[piS]);
        if (pjS.pop && pjS.pop.length) for (var qiS = 0; qiS < pjS.pop.length; qiS++) {
          var pfS = pjS.pop[qiS];
          if (popsS[pfS] !== true) { popsS[pfS] = true; popArrS.push(pfS); }
        }
        // k358：EOF 弹栈册（close 终轮——词法未闭元素标记；shim close 残余
        // per-script noExec 面——未闭 script 停滞不入执行点，词法已闭但 foreign
        // truncate 静默弹出的残余 script 仍执行）。
        if (pjS.popEof && pjS.popEof.length) {
          if (!st.popEofSet) st.popEofSet = {};
          for (var riS = 0; riS < pjS.popEof.length; riS++) st.popEofSet[pjS.popEof[riS]] = true;
        }
      };
      if (head) {
        var payF = '';
        try { payF = globalThis.__zw_html_stream_feed(st.session, head); } catch (_eSfdS) { payF = ''; }
        parsePayS(payF);
      }
      if (isClose && st.session) {
        var payC = '';
        try { payC = globalThis.__zw_html_stream_close(st.session); } catch (_eClsS) { payC = ''; }
        st.session = 0;
        parsePayS(payC);
      }
      // 刀k460s2（wptfyi-dom s2 A）：stream 会话转存 _prS.viaPolicy 后在此消费
      //（k342 起政策通道产物即含 runScripts 权威判定；旧形漏传第 4 参＝legacy
      // 双门把 caller {runScripts:false} 当否决权，runScripts-can-be-turned-on
      // 页六方法 did_run=false 根因）。off 页政策产物 false 仍关＝零回归。
      var scriptsOnS = !st.isTplContents && _p15RunScriptsOn(st.options, st.processed, st.safe, st.viaPolicy);
      var abortS = false;
      // 消毒判读底座（快照语义同旧 _p15Sanitize——st.san 在席用快照，缺席即时
      // 解析；per-op 判读直读＋keep 臂属性就地过滤，unwrap/remove 按判读分流）。
      var sanVerdictS = null;
      var sanOptsS = null;
      try {
        var bridgeS = globalThis.__zwSanBridge || null;
        if (bridgeS && typeof bridgeS.sanOpVerdict === 'function') {
          sanVerdictS = bridgeS.sanOpVerdict;
          sanOptsS = (st.san != null) ? st.san : null;
          if (sanOptsS == null && typeof bridgeS.resolveOptions === 'function') {
            var sanCfgS = (st.processed && typeof st.processed === 'object') ? st.processed.sanitizer : undefined;
            sanOptsS = bridgeS.resolveOptions({ sanitizer: sanCfgS }, st.safe);
          }
        }
      } catch (_eSanB2) { sanVerdictS = null; }
      // k358 DSR 三门（SR op／内联 sr 挂载前统一重判）：① safe 流且无显式
      // 消毒配置＝声明式根不在册（DSR 物化是 unsafe API 面语义——「does not
      // enable declarative shadow roots for subsequent innerHTML/document.write」
      // 同门；none-safe 面 expected null）；safe＋显式配置面（remove-internal
      // safe 行）物化照挂——engine close 物化无 safe 门（sr op 照达），shim 端
      // 配置在席＝config 作者显式接管模板内容处理；② 消毒配置剥
      // shadowrootmode（removeAttributes 命中）＝视同 plain template（engine
      // close 物化先于 shim 判读＝SR op/sr 字段照达，挂载前按配置重判——
      // remove-shadow-root 面 expected null）；③ sr.nodes 子树属性补滤（engine
      // 侧 sr 载荷 attrs 恒 raw 形——remove-internal 面 forbidden 残留实证）。
      // 返回真＝允许挂载。
      // https://html.spec.whatwg.org/multipage/scripting.html#attr-template-shadowrootmode
      var dsrGateS = function (srObjS) {
        var hasSanCfgS = !!(st.processed && typeof st.processed === 'object' && st.processed.sanitizer != null);
        if (st.safe && !hasSanCfgS) return false;
        var brG = globalThis.__zwSanBridge || null;
        // 探测 tag 用中性 div（template 命中 fence/unwrap 专项判读——attr 方向
        // 问题不得经专项元素判读穿透，probe9 倒置实证）。
        if (sanOptsS && brG && typeof brG.sanAttrSurvives === 'function'
            && !brG.sanAttrSurvives('div', 'shadowrootmode', sanOptsS, st.safe)) return false;
        if (sanOptsS && brG && typeof brG.sanSrNodesFilter === 'function'
            && srObjS && srObjS.nodes && srObjS.nodes.length) {
          try { srObjS.nodes = brG.sanSrNodesFilter(srObjS.nodes, sanOptsS, st.safe); } catch (_eSrNf) {}
        }
        return true;
      };
      // 落位（foster 覆盖 → redirect 父 → 根位次锚族——k355/k356 锚语义同形：
      // refS/afterRefS 静态锚、prepend lastIns→ppFirstS 回落链）。返回真＝已入树。
      var placeNodeS = function (liveP, plcP) {
        try {
          // 刀k367 A1：pending text 合并臂——spec flush pending text：插入位
          // 紧前为 Text 时字符合并进该 Text（characterData replace data 语义，
          // 零 childList 记录）。锚位解析镜像下方落位臂优先级（foster→parent
          // →replaceWrap→refS→afterModeS→prepend〔不合并：插入点在首位，紧前
          // 无邻〕→else append）。幸存节点经 st.mergedInto 交 caller 重挂
          // liveMap（保跨 chunk ap op 寻址链）；孤儿新节点不入 st.inserted
          //（abort/回滚面不触已合并内容）。mock Text 无 appendData＝守卫回落
          // 原插入臂；appendData 抛＝mergedInto 置空回落，行为不劣于现状。
          // https://html.spec.whatwg.org/multipage/parsing.html#flush-pending-text
          if (liveP && liveP.nodeType === 3) {
            var mgPrev = null;
            if (plcP.foster) {
              try { mgPrev = plcP.foster.previousSibling || null; } catch (_eMgF) { mgPrev = null; }
            } else if (plcP.ref) {
              // 刀k476：region 插入点驻留形合并锚镜像（插入位紧前＝ref 前邻）。
              try { mgPrev = plcP.ref.previousSibling || null; } catch (_eMgRf) { mgPrev = null; }
            } else if (plcP.parent) {
              try { mgPrev = plcP.parent.lastChild || null; } catch (_eMgP) { mgPrev = null; }
            } else if (st.replaceWrap) {
              try { mgPrev = st.container.lastChild || null; } catch (_eMgW) { mgPrev = null; }
            } else if (refS) {
              try { mgPrev = refS.previousSibling || null; } catch (_eMgR) { mgPrev = null; }
            } else if (afterModeS) {
              // after 位锚为空（target 是末子）时插入臂 insertBefore(n, null)＝
              // 尾插——合并锚镜像有效插入点前邻＝container.lastChild，与上方
              // else 臂同形；照读 afterRefS.previousSibling 对 null 抛＝零合并
              //（streamAfterHTML 文本分裂 expected 1 got 2 根因）。
              // https://html.spec.whatwg.org/multipage/parsing.html#flush-pending-text
              try { mgPrev = afterRefS ? (afterRefS.previousSibling || null) : (st.container.lastChild || null); } catch (_eMgA) { mgPrev = null; }
            } else if (pos !== 'prepend') {
              try { mgPrev = st.container.lastChild || null; } catch (_eMgC) { mgPrev = null; }
            }
            if (mgPrev && mgPrev.nodeType === 3 && typeof mgPrev.appendData === 'function') {
              var mgData = '';
              try { mgData = String(liveP.data == null ? '' : liveP.data); } catch (_eMgD) { mgData = ''; }
              st.mergedInto = mgPrev;
              var _moOldK369 = null;
              try { _moOldK369 = mgPrev.data == null ? null : String(mgPrev.data); } catch (_eMgOk) { _moOldK369 = null; }
              try { mgPrev.appendData(mgData); } catch (_eMgAd) { st.mergedInto = null; }
              // k369（wptfyi-dom pending-text F1）：视图内 mock 文本合并不经引擎
              // appendData trap（IDL 原型路由直写 plain 字段——无 sel/handle 无引擎
              // 汇流臂）＝字符合并生效但零记录。按 k91 父是 template content 视图
              // 补投 characterData（'h:'+__zwTplMoKey 合成键；part15 在主 IIFE 外，
              // 经 part01 导出桥 __zw_mo_notify_text_parent 进 _mo_notify 汇流点，
              // handle=合成键精确投递，characterData 面无 R51/s109 越权副作用）。
              // oldValue 取并前快照；observer 未请求时 deliverToId 恒填 null。
              // https://dom.spec.whatwg.org/#mutationobserver-characterdata
              try {
                var _moVwK369 = mgPrev.parentNode;
                if (_moVwK369 && _moVwK369.__zwTplContentViewSlot === true && _moVwK369.__zwTplMoKey != null) {
                  globalThis.__zw_mo_notify_text_parent(null, _moVwK369.__zwTplMoKey, mgPrev, _moOldK369);
                }
              } catch (_eMgVw) {}
              if (st.mergedInto) return true;
            }
          }
          if (plcP.foster) {
            // k358：foster 落位随 target 现位（target 自父前插——嵌套形 target
            // 父＝写体内层元素非容器，container.insertBefore 越层引用 refNode
            // 非子＝NotFoundError 静默丢；spec foster 位＝target 父内 target 前）。
            var fpP = null;
            try { fpP = plcP.foster.parentNode || null; } catch (_eFpP) { fpP = null; }
            if (!fpP) return false;
            fpP.insertBefore(liveP, plcP.foster);
          } else if (plcP.ref) {
            // 刀k476：region 插入点驻留（ref 在父内＝前插保流序；ref 被流内
            // script 摘除/移位＝批臂 useRefB 同款校验，回落尾插不弃内容）。
            var rpK476 = null;
            try { rpK476 = plcP.ref.parentNode || null; } catch (_eRpK476) { rpK476 = null; }
            if (rpK476 === plcP.parent && rpK476) plcP.parent.insertBefore(liveP, plcP.ref);
            else plcP.parent.appendChild(liveP);
          } else if (plcP.parent) {
            plcP.parent.appendChild(liveP);
          } else if (st.replaceWrap) st.container.appendChild(liveP);
          else if (refS) st.container.insertBefore(liveP, refS);
          else if (afterModeS) st.container.insertBefore(liveP, afterRefS);
          else if (pos === 'prepend') {
            // prepend 写序保持（spec 插入点驻留形）：首批锚＝创建时快照
            // ppFirstS（k355——call 与首冲刷间他动增删子面，插入点驻留创建时
            // 参考子/空目标＝尾插域）；后续批插上一批末节点之后保写序（双写案
            // got "21" 反转形实证）。k356 lastIns 链序贯回落＋锚位校验——lastIns
            // 被批内 script 移出容器时 nextSibling 读异父域，回落 ppFirstS
            //（创建时参考子仍在容器＝锚活）保插入点驻留语义。
            var anchorP = null;
            if (st.lastIns) {
              try { anchorP = st.lastIns.nextSibling || null; } catch (_eLiP) { anchorP = null; }
              if (anchorP) {
                try { if (anchorP.parentNode !== st.container) anchorP = null; } catch (_eLiaP) { anchorP = null; }
              }
            }
            if (!anchorP) {
              anchorP = ppFirstS || null;
              if (anchorP) {
                try { if (anchorP.parentNode !== st.container) anchorP = null; } catch (_ePpFP) { anchorP = null; }
              }
            }
            try {
              // 刀k475（wptfyi-dom）：锚缺位（lastIns/ppFirstS 皆空——插入点驻留
              // 尾插形）时 insertBefore(n, null) 的结构 wire 半态——parentNode 已设
              // 而 childNodes 域未入（R140 live NL 缓存与 overlay 域未同步：r2 插桩
              // placed@CONTAINER[-1] 实锤；容器空时同形调用正常＝非空容器 ref-null
              // 分支特有）。k438TplForPatchS 的 marker DFS 读 childNodes 域 miss＝
              // M4-prepend ctor null 根因。修＝该态插入前显式触达 childNodes 视图
              // （R140 getter 的 __zwRefresh 物化融合视图——读序依赖显式化；adopt
              // 域 prepend 变体此前靠上游隐式读序幸存）。anchorP 非 null 的 ref
              // 分支无脱节证据，不触读保热路径。
              // https://html.spec.whatwg.org/multipage/parsing.html#flush-pending-text
              if (anchorP == null) { try { st.container.childNodes.length; } catch (_eK475sync) {} }
              st.container.insertBefore(liveP, anchorP);
            } catch (_ePpInsP) {
              try { st.container.appendChild(liveP); } catch (_ePpIns2P) { return false; }
            }
            st.lastIns = liveP;
          } else st.container.appendChild(liveP);
          return true;
        } catch (_eInsP) { return false; }
      };
      // stash mock DSR 探测（shadowrootmode 属性在案——值大小写无关；mock
      // attributes 数组 {name}/{n} 双形消费）。
      var mockHasDsrS = function (mkD) {
        try {
          var atsD = mkD && mkD.attributes;
          if (atsD && atsD.length) {
            for (var diD = 0; diD < atsD.length; diD++) {
              var adD = atsD[diD];
              var nmD = adD ? (adD.name != null ? adD.name : adD.n) : null;
              if (nmD != null && String(nmD).toLowerCase() === 'shadowrootmode') return true;
            }
          }
        } catch (_eDsrD) {}
        return false;
      };
      // 刀k438（wptfyi-dom）：mock 属性值读取（mirror mockHasDsrS 数组双形消费
      // {name}/{n}＋{value}/{v}——stream stash mock 经工厂件 name/value 形，Rust
      // 裸条目 n/v 形）。返回字符串值或 null（缺席）。attrName 传小写字面量。
      var mockAttrS = function (mkD, attrName) {
        try {
          var atsD = mkD && mkD.attributes;
          if (atsD && atsD.length) {
            for (var diD = 0; diD < atsD.length; diD++) {
              var adD = atsD[diD];
              var nmD = adD ? (adD.name != null ? adD.name : adD.n) : null;
              if (nmD != null && String(nmD).toLowerCase() === attrName) {
                var vD = adD.value != null ? adD.value : adD.v;
                return vD == null ? '' : String(vD);
              }
            }
          }
        } catch (_eMaD) {}
        return null;
      };
      // 刀k438：PI data 的 name 文法（part15c _dpuPiName 同式——大小写敏感键名、
      // 双/单引号/裸值三形；本单元不可跨引 _dpu* 私名，逐字镜像）。
      // 刀k532：严格伪属性文法镜像（part15c _dpuPiAttrs/_dpuPiName 同体——重复
      // 名/裸名/非 XML Name 名/无空白紧贴/junk 前后缀/引号未闭合整 data 报错；
      // 前缀剥＋变异尾问号剥同制），stream 面畸形 marker 与静态面同口径。
      var k438PiAttrsS = function (sD) {
        var attrsD = {};
        var iD = 0;
        var nD = sD.length;
        var guardD = 0;
        var wsReD = /\s/;
        var nameStartReD = /[A-Za-z_:]/;
        var nameChReD = /[A-Za-z0-9._:\-]/;
        while (iD < nD) {
          if (++guardD > 200) return null;
          while (iD < nD && wsReD.test(sD.charAt(iD))) iD++;
          if (iD >= nD) break;
          if (!nameStartReD.test(sD.charAt(iD))) return null;
          var jD = iD + 1;
          while (jD < nD && nameChReD.test(sD.charAt(jD))) jD++;
          var nmD = sD.slice(iD, jD);
          iD = jD;
          while (iD < nD && wsReD.test(sD.charAt(iD))) iD++;
          if (sD.charAt(iD) !== '=') return null;
          iD++;
          while (iD < nD && wsReD.test(sD.charAt(iD))) iD++;
          var qD = sD.charAt(iD);
          var valD;
          if (qD === '"' || qD === "'") {
            var kD = sD.indexOf(qD, iD + 1);
            if (kD < 0) return null;
            valD = sD.slice(iD + 1, kD);
            iD = kD + 1;
          } else {
            var k2D = iD;
            while (k2D < nD && !wsReD.test(sD.charAt(k2D)) && sD.charAt(k2D) !== '?') k2D++;
            if (k2D === iD) return null;
            valD = sD.slice(iD, k2D);
            iD = k2D;
          }
          if (Object.prototype.hasOwnProperty.call(attrsD, nmD)) return null;
          attrsD[nmD] = valD;
          if (iD < nD && !wsReD.test(sD.charAt(iD))) return null;
        }
        return attrsD;
      };
      var k438PiNameS = function (dataD) {
        var sD = String(dataD == null ? '' : dataD);
        if (sD.length > 1 && sD.charAt(sD.length - 1) === '?') sD = sD.slice(0, -1);
        var mPD = /^\?(start|marker|end)(?=[\s])/.exec(sD);
        if (mPD) sD = sD.slice(mPD[0].length);
        else if (/^\?(start|marker|end)$/.test(sD)) sD = '';
        var attrsD = k438PiAttrsS(sD);
        if (!attrsD) return undefined;
        return Object.prototype.hasOwnProperty.call(attrsD, 'name')
          ? attrsD['name'] : undefined;
      };
      // 刀k438：活树 marker 走查器（scoped 域＝st.container，mirror part15c
      // _dpuFindTarget 活 PI 路径减 tplSeen——模板未入树＝全容器树序首个同名
      // marker 即目标，k329 target-first 同名首中同口径）。region＝start 后同父
      // 首个 end 界（无则 -1＝延至父尾）；point＝marker PI。降级 comment 通道不
      // 收（流容器 PI 恒解析期活形——降级 regime 是 shadow 根序列化回环域）。
      // 返回 {kind, pi, parent, idx, endIdx, endRef} | null。
      var k438FindMarkerS = function (rootF, nameF) {
        var stackF = [{ nd: rootF, par: null }];
        var guardF = 0;
        while (stackF.length && guardF++ < 100000) {
          var curF = stackF.pop();
          if (!curF || !curF.nd) continue;
          var kidsF = null;
          try { kidsF = curF.nd.childNodes; } catch (_eFmK) { kidsF = null; }
          if (!kidsF || !kidsF.length) continue;
          var kiF = 0;
          // 正序扫本层（同名首中优先——pre-order 位次语义）。
          for (kiF = 0; kiF < kidsF.length; kiF++) {
            var knF = kidsF[kiF];
            if (!knF) continue;
            var ntF = 0;
            try { ntF = knF.nodeType; } catch (_eFmN) { ntF = 0; }
            if (ntF !== 7) continue;
            var tF = '';
            try { tF = String(knF.target || ''); } catch (_eFmT) { tF = ''; }
            if (tF !== 'start' && tF !== 'marker') continue;
            if (k438PiNameS(knF.data) !== nameF) continue;
            var endIF = -1;
            var endRF = null;
            if (tF === 'start') {
              // 刀k511：stream 面界定栈式化（part15c-dpu `_dpuFindTarget` D1 同款
              // 语义——end 一律关栈顶不看名；start 形任何名含空名压栈；单层场景
              // ＝旧「线性首扫」逐点重合零回归）。unclosed endIF=-1 延伸臂不变。
              // https://github.com/WICG/declarative-partial-updates
              var _k511dep = 1;
              for (var siF = kiF + 1; siF < kidsF.length; siF++) {
                var snF = kidsF[siF];
                if (!snF || snF.nodeType !== 7) continue;
                var stF = '';
                try { stF = String(snF.target || ''); } catch (_eFmE) { stF = ''; }
                if (stF === 'start') { _k511dep++; continue; }
                if (stF === 'end') {
                  _k511dep--;
                  if (_k511dep === 0) { endIF = siF; endRF = snF; break; }
                }
              }
            }
            return { kind: (tF === 'marker') ? 'point' : 'region', pi: knF, parent: curF.nd,
              idx: kiF, endIdx: endIF, endRef: endRF };
          }
          // 元素子逆序入栈（保 pre-order 弹出序）。
          for (kiF = kidsF.length - 1; kiF >= 0; kiF--) {
            var keF = kidsF[kiF];
            if (!keF) continue;
            var neF = 0;
            try { neF = keF.nodeType; } catch (_eFmNe) { neF = 0; }
            if (neF === 1) stackF.push({ nd: keF, par: curF.nd });
          }
        }
        return null;
      };
      // 刀k438：升级入队（spec backup element queue 的 microtask checkpoint 近形
      // ——任务栈空时点自然排水，先于测试 after_task 宏任务；与 B 族检查点桥时点
      // 同窗）。宿主桥缺席静默跳过＝既有行为；微任务内 abortSeen/closed 守卫——
      // abort 后不再升级。
      var k438QueueUpgradeS = function (rootsQ) {
        var fireQ = function () {
          try {
            if (st.abortSeen === true || st.closed === true) return;
            if (typeof globalThis.__zwCeAttachForAdded === 'function') {
              globalThis.__zwCeAttachForAdded(rootsQ, false);
            }
          } catch (_eQ4u) {}
        };
        if (typeof queueMicrotask === 'function') {
          try { queueMicrotask(fireQ); return; } catch (_eQ4q) {}
        }
        fireQ();
      };
      // 刀k438 C-M5（wptfyi-dom）：is= 模板 shadowrootmode parse 期 attach（流面
      // 客制化 template 臂——spec DSR 随 parse 附着＋customized built-in 升级在随
      // 后 checkpoint；旧形＝close 终轮 Rust 物化/SR op 下发，assert 前从不 close
      // 的 reentrancy 面 attach 永不发生——zz-k438-c 定谳 shadowHtml=NO-SR）。plain
      // 形（无 is=）不走本臂——保持 close 既有路径（stream-html-with-declarative-
      // shadow-root／stream-html-sanitizer 绿页零漂移）；mode 非法值同旧形（spec
      // 视同 plain template）。内容走既有工厂 mock 直推视图（close 路径
      // _zwMBuildDeepTreeNode 同种）；safe/消毒门经 dsrGateS（k358 三门同制）。
      // 返回真＝stash 已消费。
      // https://html.spec.whatwg.org/multipage/scripting.html#attr-template-shadowrootmode
      var k438IsDsrAttachS = function (fidA, recA) {
        var mkA = recA.mock;
        var isA = mockAttrS(mkA, 'is');
        if (isA == null || isA === '') return false;
        if (!mockHasDsrS(mkA)) return false;
        if (!recA.plc || !(recA.plc.parent || recA.plc.foster)) return false;
        var hostA = recA.plc.parent || recA.plc.foster;
        try { if (hostA && hostA.__zwDeclarativeSR != null) { delete st.pendStash[fidA]; return true; } } catch (_eA4g) {}
        var modeA = mockAttrS(mkA, 'shadowrootmode');
        var srA = { m: (modeA == null ? '' : String(modeA).toLowerCase()), nodes: [] };
        if (!srA.m || (srA.m !== 'open' && srA.m !== 'closed')) return false;
        if (!dsrGateS(srA)) {
          return false;
        }
        try {
          if (mockAttrS(mkA, 'shadowrootdelegatesfocus') != null) srA.d = true;
          if (mockAttrS(mkA, 'shadowrootclonable') != null) srA.c = true;
          if (mockAttrS(mkA, 'shadowrootserializable') != null) srA.s = true;
          var saA = mockAttrS(mkA, 'shadowrootslotassignment');
          if (saA != null) srA.sa = String(saA).toLowerCase();
          var rtA = mockAttrS(mkA, 'shadowrootreferencetarget');
          if (rtA != null) srA.rt = String(rtA);
          var asasA = mockAttrS(mkA, 'shadowrootadoptedstylesheets');
          if (asasA != null) srA.asas = String(asasA);
        } catch (_eA4ex) {}
        if (sanVerdictS && sanOptsS) { try { sanMockTreeS(mkA); } catch (_eA4s) {} }
        var kidsA = (Array.isArray(mkA._zwTplContentKids) && mkA._zwTplContentKids.length)
          ? mkA._zwTplContentKids.slice() : ((mkA.childNodes && mkA.childNodes.length) ? mkA.childNodes.slice() : []);
        var attachedA = false;
        try {
          if (globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
            globalThis.__zwSanBridge.attachSrView(hostA, srA, false);
            if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
              globalThis.__zwSanBridge.transferDeclarativeSR(hostA, hostA);
            }
            attachedA = true;
          }
        } catch (_eA4at) { attachedA = false; }
        if (attachedA) {
          var viewA = null;
          try { viewA = hostA.__zwDeclarativeSR || null; } catch (_eA4v) { viewA = null; }
          if (viewA) {
            for (var kiA = 0; kiA < kidsA.length; kiA++) {
              try {
                if (typeof viewA.appendChild === 'function') viewA.appendChild(kidsA[kiA]);
                else if (Array.isArray(viewA.childNodes)) viewA.childNodes.push(kidsA[kiA]);
              } catch (_eA4p) {}
            }
          }
        }
        k438QueueUpgradeS([mkA]);
        delete st.pendStash[fidA];
        return true;
      };
      // 刀k438 C-M4/A-M2（wptfyi-dom）：template[for] parse 期区域应用（流面——
      // spec template for start tag 处理点：find markers→清 marker 区旧内容→内容
      // 随流进区。旧形＝close 终局 bulk apply（dpuTplFor 旗＋__zwDpuApplyScoped）
      // ——assert 前从不 close 的 reentrancy 面 patch 永不发生＝a2-v3 树形定谳）。
      // 内容走正常物化/插入路径＝CE 构造＋连接反应免费获得（k329 close 通道
      // innerHTML 重建臂 ctor=NOT-RAN——probe-solo-findings 定谳）。marker 未命中
      // ＝不消费不中止（模板落惰性原形＋close bulk apply 无匹配 no-op——
      // stream-insertion-logic displaced 两案保形；其写拒来自锚死，不经本臂）。
      // sanitize 属性面（declarative fragment API 域）不走本臂——静态臂既有语义。
      // 刀k594：src 面同豁免——k591 引入的 template[src] 消费语义走 DPU 收集
      // 臂取回后应用（sanitize-nested#2/3 铁证：无 attr src 模板落本臂＝start
      // tag 区域初清＋空 inline 内容消费＋模板不落 DOM，__zwDpuApplyScoped
      // 永不可见＝src 臂 kick 零触发→waitForElement 悬挂成页 TO）；src 模板
      // 落惰性原形由 close bulk apply（dpuTplFor 旗）收口。
      // 返回真＝stash 已消费。
      // https://github.com/WICG/declarative-partial-updates
      var k438TplForPatchS = function (fidB, recB) {
        var mkB = recB.mock;
        // 刀k476 锚死守卫（k354 同源判）：刀前本函数仅 is= 面可达（plain 模板
        // 无 pop 账＝popsS 恒假跳过）；刀k476 L1 全模板 pop 送达后 plain 模板
        // pop 点直达本臂——ref_node 已被流内 script 移除（displaced 族）时不得
        // 清扫/patch。判死返 false＝落 flushStashS k354 判死 abort（批臂同
        // trace：不清扫不 patch、write 拒、已随流内容保留）。
        // https://github.com/WICG/declarative-partial-updates
        if (_p15AnchorDead && _p15AnchorDead()) return false;
        // 刀k476（wptfyi-dom）：streamed 模板 finalize——内容已随流逐 op live 进区
        // （E op 处理点 streamTgt 改道，见 procOpS 臂），pop 点跳批物化（mock 树
        // 惰性空形批物化＝空壳覆盖流式产物破坏 token 级语义——M2 abort 面批物化
        // 任何排序均不可达，recon-k476 定谳）；upgrade 队（plain 模板 mock no-op
        // 近形，is= 面不经本臂维持批臂）＋stash 消费。region 清扫已在 start tag
        // 处理点完成（spec「removed when the start tag was processed」，不复扫）。
        // https://github.com/WICG/declarative-partial-updates
        if (recB.streamTgt) {
          k438QueueUpgradeS([mkB]);
          // 刀k508：streamed finalize marker 摘除——区域内容已随流落位（E op
          // streamTgt 改道），`</template>` 收口须摘 start PI＋end 界（spec
          // markers removed；probe r2 got `<div>New content<?start name="p"?></div>`
          // ＝仅缺本清扫）。k476 start-tag 臂留 PI 作流式游标 ref，本点摘除；
          // ref＝(endRef||pi) 先摘 ref；残余 start PI 补摘限恒等原锚
          //（刀k508-r1d——流内容内嵌 start PI 是重锚不摘，见 :2200 恒等门）。
          // displaced 族锚死已由 :2168
          // _p15AnchorDead 守卫返 false，不进本臂。
          // 刀k508-r1b：abort 再入守卫——abort() 置旗（deferred k387AbortReq／
          // immediate abortSeen，:2235 同款对偶）后 markers 须保留（spec abort
          // 语义；domparsing stream-html-reentrancy foster-parented CE 案
          // 3F＝无守卫时本摘除吞 abort 面实证）。
          // https://github.com/WICG/declarative-partial-updates
          if (st.k387AbortReq !== true && st.abortSeen !== true) {
            try {
              var _k508rf = recB.streamTgt && recB.streamTgt.ref;
              if (_k508rf && _k508rf.parentNode) {
                _k508rf.parentNode.removeChild(_k508rf);
              }
              var _k508for = mockAttrS(mkB, 'for');
              if (_k508for != null && _k508for !== '') {
                // 刀k532：残余原锚直摘（spec「markers removed at template
                // close」——摘对象 = 本模板 start-tag 时锚定的 streamTgt.pi 本体，
                // 不经同名首中重找）。旧 k508-r1d 形 = find 首中 + pi===streamTgt.pi
                // 恒等守卫——补内容内嵌同名 PI（multiTpl `X<?marker name="b">`）
                // 物化进区后树序先于原锚，find 返回内容 PI、恒等守卫恒假＝原锚
                // 逃逸存活（got `XY<?marker name="b"?> content`；r1d 防的重靶
                // 误摘不复发：直摘对象是原锚本体，内容重锚节点不在此列）。
                var _k508pi = recB.streamTgt.pi;
                if (_k508pi && _k508pi.parentNode) {
                  try { _k508pi.parentNode.removeChild(_k508pi); } catch (_eK532sw) {}
                }
              }
            } catch (_eK508sw) {}
          }
          delete st.pendStash[fidB];
          return true;
        }
        var forB = mockAttrS(mkB, 'for');
        if (forB == null || forB === '') return false;
        // 刀k594：src 豁免同 sanitize 门（k591 template[src] 走 DPU 取回消费，
        // 非流式区域语义——无 inline 内容空消费＝区域清空模板自摘）。
        if (mockAttrS(mkB, 'sanitize') != null || mockAttrS(mkB, 'src') != null) return false;
        if (sanVerdictS && sanOptsS) { try { sanMockTreeS(mkB); } catch (_eB4s) {} }
        var tgtB = k438FindMarkerS(st.container, forB);
        if (!tgtB) return false;
        if (tgtB.kind === 'region') {
          // 区域初清（start 后至 end 界既有子摘除——marker 本体不动；part15c
          // _dpuClearRegion 同语义，idx/endIdx 同 tick 内无漂移）。
          // 刀k534：移除循环按 spec prepare-content-patching——①逐节点 parent
          // 非空复检（移除派 pagehide，处理器可变异 DOM）；②被移除子树活
          // iframe 逐个派 pagehide；③全程在 scope node document 的
          // throw-on-dynamic-markup-insertion counter 置位窗内（流式案
          // parserDocument 是惰性 fragment parser 文档，不抬）。
          // https://html.spec.whatwg.org/multipage/scripting.html#prepare-content-patching
          // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#throw-on-dynamic-markup-insertion-counter
          try {
            var kidsCB = tgtB.parent.childNodes;
            if (kidsCB && kidsCB.length) {
              var killToB = tgtB.endIdx >= 0 ? tgtB.endIdx : kidsCB.length;
              var doomedB = [];
              for (var jb = tgtB.idx + 1; jb < killToB && jb < kidsCB.length; jb++) doomedB.push(kidsCB[jb]);
              var _sd534 = null;
              try {
                _sd534 = (st.container && st.container.nodeType === 9)
                  ? st.container : ((st.container && st.container.ownerDocument) || null);
              } catch (_e534sds) { _sd534 = null; }
              if (!_sd534 && typeof globalThis.document !== 'undefined') _sd534 = globalThis.document;
              if (_sd534) _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) + 1;
              try {
                for (var rb = 0; rb < doomedB.length; rb++) {
                  var _dp534B = null;
                  try { _dp534B = doomedB[rb].parentNode; } catch (_e534dpB) { _dp534B = null; }
                  if (!_dp534B) continue;
                  try {
                    if (typeof globalThis.__zwFireIframePagehideForNode === 'function') {
                      globalThis.__zwFireIframePagehideForNode(doomedB[rb]);
                    }
                  } catch (_e534phB) {}
                  try { _dp534B.removeChild(doomedB[rb]); } catch (_eB4cr) {}
                }
              } finally {
                if (_sd534) _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) - 1;
              }
            }
          } catch (_eB4clr) {}
        }
        var srcB = (Array.isArray(mkB._zwTplContentKids) && mkB._zwTplContentKids.length)
          ? mkB._zwTplContentKids : ((mkB.childNodes && mkB.childNodes.length) ? mkB.childNodes : null);
        // 刀k438：升级队列＝模板 mock＋落位实节点（spec backup element queue 面
        // ——内容 CE 升级对象是插入产物节点；仅 mock 队列时 rebuild 壳未按 is=
        // 定制构造、自主 CE 不构造＝a2 探针 ctor=NOT-RAN 定谳）。
        var upB = [mkB];
        if (srcB && srcB.length) {
          var refB = (tgtB.kind === 'region') ? (tgtB.endRef || tgtB.pi) : tgtB.pi;
          for (var ib = 0; ib < srcB.length; ib++) {
            // 刀k387：子间 abortReq/abortSeen 检查——CE 反应中 abort 在飞即停
            //（「drops text/elements that the current token would insert」同口径；
            // 已落位内容存活＝LightAbortState 保内容臂语义）。
            if (st.k387AbortReq === true || st.abortSeen === true) break;
            var liveB = null;
            try { liveB = _p15Materialize(srcB[ib], st.container, st.safe); } catch (_eB4m) { liveB = null; }
            if (!liveB) continue;
            try {
              var useRefB = false;
              if (refB) { var rpB = null; try { rpB = refB.parentNode; } catch (_eB4rp) { rpB = null; } useRefB = rpB === tgtB.parent; }
              if (useRefB) tgtB.parent.insertBefore(liveB, refB);
              else tgtB.parent.appendChild(liveB);
            } catch (_eB4ins) { continue; }
            st.inserted.push(liveB);
            upB.push(liveB);
          }
        }
        k438QueueUpgradeS(upB);
        delete st.pendStash[fidB];
        return true;
      };
      // k354 第二判定位（v4 会话形）：逐 script 执行位不复校（旧 v3 形「后续
      // op 在队即 abort」过射——临时位移容忍面：恢复脚本复位锚后流须继续，
      // foster 解位丢弃面不产创建无判定点）。判收拢到冲刷尾（本函数尾）：
      // 锚死＋head 尾末个 `</script>` 后非空白＝写拒（消毒剔除 token／杂散
      // 闭标签 `</b>`／script 后文本面）；末 op 且零尾内容＝宽容继续（「moving
      // ref back ... continue」案）；跨 feed pop 的 script 闭标签不在本 head＝
      // 宽容继续（scIxP miss）。mid-op 物化面由 op 级检查点把守。
      // k358：template stash 内容消毒（整装面 contents 子绕过逐 op 判读——
      // pop 物化前递归补验：remove 剔除、unwrap 并位（template 子级 unwrap＝
      // contents 子弃——light 树无 contents 面，replaceWithChildrenElements
      // 「shouldn't allow escaping template」钉面）；keep 臂属性滤已在
      // sanOpVerdict 内。旧批臂 _p15Sanitize 活树递归（contents fragment 同走）
      // 同语义。
      // https://wicg.github.io/sanitizer-api/
      var sanMockTreeS = function (mk) {
        if (!mk) return;
        // k365（wptfyi-dom）：contents 槽与 light childNodes 双列走（template
        // stash mock 子级经 k365 槽分流后驻槽列，直推列恒空——单列走漏槽列
        // 消毒面＝keep 臂属性滤失效）。splice/递归按列引用操作，语义不变。
        var _k365Lists = [mk.childNodes];
        try { if (Array.isArray(mk._zwTplContentKids)) _k365Lists.push(mk._zwTplContentKids); } catch (_eK365Ls) {}
        for (var _k365Li = 0; _k365Li < _k365Lists.length; _k365Li++) {
          var mkL = _k365Lists[_k365Li];
          if (!mkL || !mkL.length) continue;
          for (var sm = 0; sm < mkL.length; sm++) {
            var ch = mkL[sm];
            if (!ch) continue;
            var chTagS = '';
            try { chTagS = String(ch.tagName || ch.localName || '').toUpperCase(); } catch (_eSmT) { chTagS = ''; }
            var vdS2 = 'keep';
            try { vdS2 = sanVerdictS(ch, sanOptsS, st.safe); } catch (_eSmV) { vdS2 = 'keep'; }
            if (vdS2 === 'remove') { mkL.splice(sm, 1); sm--; continue; }
            if (vdS2 === 'unwrap') {
              var hoistS = (chTagS === 'TEMPLATE') ? [] : (ch.childNodes || []);
              var argsS = [sm, 1].concat(hoistS);
              Array.prototype.splice.apply(mkL, argsS);
              sm += hoistS.length - 1;
              for (var hrS = 0; hrS < hoistS.length; hrS++) sanMockTreeS(hoistS[hrS]);
              continue;
            }
            sanMockTreeS(ch);
          }
        }
      };
      // stash 整装物化（pop 点＝闭标签处理点＝spec 执行点）：完整 mock
      //（文本/contents 已入 childNodes）→ 物化（script/template 豁免形 raw 直
      // 插——R368 盖章/R51c 子树展开消费完整形）→ 落位（开元素期捕获位次）→
      // 记账 → script 执行。plc＝{foster, parent} 活节点引用（创建时解析）。
      var flushStashS = function (fidRun, idxRun, noExecRun) {
        // 刀k387（wptfyi-dom，2026-12-14）：drain 期 abortReq 检查——sink.abort
        // 在飞置旗（见彼处注），整装臂入口即停（后续 stash 永不物化＝spec
        // 「tokenizer stops after the current token」；本 stash 亦弃＝当前 token
        // 之后的 token 全部不插入）。

        var recRun = st.pendStash[fidRun];
        if (!recRun || recRun.root !== true) return;
        // k358 F1：template 整装内容补验（先于物化——剔除/并位改写 mock 后
        // 消费完整形）。
        var tagMockRun = '';
        try { tagMockRun = String(recRun.mock.tagName || recRun.mock.localName || '').toUpperCase(); } catch (_eTgMR) { tagMockRun = ''; }
        if (tagMockRun === 'TEMPLATE' && sanVerdictS && sanOptsS) {
          try { sanMockTreeS(recRun.mock); } catch (_eSanTs) {}
        }
        // k354 检查点（整装臂）：script 豁免（恢复脚本形须执行——临时位移案
        // script2 复位锚），非 script 根物化前锚复校判死（inert 断言面——锚死
        // 后续永不创建；stash 子树 CE 在物化步构造）。
        if (tagMockRun !== 'SCRIPT' && _p15AnchorDead && _p15AnchorDead()) {
          abortS = true;
          return;
        }
        delete st.pendStash[fidRun];
        var liveRun = _p15Materialize(recRun.mock, st.container, st.safe);
        if (!liveRun) return;
        var tagRun = '';
        try { tagRun = String(liveRun.tagName || '').toUpperCase(); } catch (_eTgRun) { tagRun = ''; }
        // already-started 章先于落位——引擎插入臂对入树 script 自动执行
        //（k356 P2 ran:2 直证形；印后置＝插入臂执行①＋_p15EvalScripts 执行②
        // ＝move_table 第二跑 append(null) 伪影）。旧 parse 产物臂同序
        //（_p15Stamp 先印后物化，part15:336 章）。
        // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
        if (tagRun === 'SCRIPT') {
          try { liveRun.__zwFragNoExec = true; } catch (_eStRun) {}
          // 刀k377（wptfyi-dom）：子锚/前插/嵌入位物化产物身份补盖（identity-first，
          // 先于落位 wire）——R368 plain 子盖章只在 appendChild 入口臂（part04），
          // insertBefore wire 臂无对应面：refS/afterModeS/prepend/foster 落位的
          // SCRIPT 无 __zwHandle/__zwSelector，kick 直撞 _zwPrepareSrcScriptGate
          // 首行身份门**同步 bail**（cb 同拍返＝blocked 即清、解析永不阻塞、外链
          // 永不取回执行——zz-k377-p4a 探针定谳：kick h=undefined＋s96-in 未达＋
          // write 15ms 同步跑完全 chunk）。章必须贴在 wire 之前＝handle 随
          // insertBefore 入树（宿主索引可寻址、snapshot 可查）——kick 块内补章则
          // mock 章与宿主树节点断链，k371 exec369 qSA 复验兜底面同 handle 永远
          // miss（p4a 补章复跑 exec369 live=false SKIP 实证）。落位后自动执行由
          // 上方 __zwFragNoExec 印压制（insertBefore wire 臂 s120 门 _s97ibFrag
          // 先置拦截，双执行根除序同 k356）；k369 kick 摘章＋run-once 清理照常。
          // fragment-face 容器（模板 contents/ShadowRoot——inert 解析域）不盖章
          //（R368 容器门同口径，容器 registry 语义保真）；append/嵌套
          // appendChild 位既有 R368 章先至，本臂 no-op 零变化。spec：流解析产物
          // 入活文档即 parser-inserted script，prepare-the-script-element 取回臂
          // 以元素身份为前提（src/defer/async/nomodule 判读走 mock 属性 API，
          // host 属性回填 R4004 面此路径无消费）。
          // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
          if (liveRun.__zwHandle == null && liveRun.__zwSelector == null
              && !(st.container && st.container.nodeType === 11)
              && typeof __zw_create_element === 'function') {
            try {
              liveRun.__zwHandle = __zw_create_element('script');
              (globalThis._zwHandleCreateTag = globalThis._zwHandleCreateTag || {})[liveRun.__zwHandle] = 'script';
            } catch (_e377st) {}
          }
        }
        st.mergedInto = null;
        if (!placeNodeS(liveRun, recRun.plc)) return;
        if (st.mergedInto) {
          // 刀k367 A1：stash 整装同形消费——liveMap[fid] 重挂幸存节点（跨
          // chunk ap op 寻址保真）、孤儿新节点不入 st.inserted（与下方物化臂
          // 消费块同口径）。
          if (fidRun != null) st.liveMap[fidRun] = st.mergedInto;
          st.mergedInto = null;
        } else {
          st.inserted.push(liveRun);
          st.liveMap[fidRun] = liveRun;
        }
        if (tagRun === 'SCRIPT') {
          // k358：close 残余整装 script 不执行（未闭 `<script` 滞留 buffer——
          // close feed 收尾才入 stash，无 pop 观测口；spec：未达 parser-inserted
          // 「prepare」执行点的滞留 script 随 EOF 停滞——旧批臂尾持不批入同制，
          // 「Unclosed <script> at close() never runs ... marked already
          // started」钉面＝入树＋already-started 印＋零执行）。
          // https://html.spec.whatwg.org/multipage/parsing.html#prepare-the-script-element
          if (!noExecRun && scriptsOnS) {
            // 刀k461b（wptfyi-dom）_k461b：intended document 门——容器现属文档
            // 已离开流开启文档（target 中途移入他文档）＝物化产物 node document
            // （随插入容器文档）与 parser-inserted intended document（流开启
            // 文档，stateS.docAtOpen 固定捕获）分叉，prepare-the-script-element
            // 「intended document ≠ node document → return」＝**任一** window
            // 都不执行（原 window 与新文档 window 双 false——真案 SVG-moved
            // 195/196 双 assert_false 面）。已落位元素保留（parsing continues
            // 断言面），仅跳过下方执行链；同文档移动不触发（零变化）；pre-move
            // 冲刷脚本已按当时点执行（时点语义保持）。
            // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
            try {
              if (st.docAtOpen && st.container && st.container.ownerDocument
                  && st.container.ownerDocument !== st.docAtOpen) {
                return;
              }
            } catch (_eK461bGate) {}
            try { liveRun.__zwP15ScriptRan = true; } catch (_eRrRun) {}
            if (_p15Connected(st.container)) {
              // 刀k380b（wptfyi-dom，2026-12-14）：跨文档容器的宿主 iframe 活性
              // 门——k380b 连通臂（_p15Connected 跨文档走链）放行的 iframe 文档
              // 容器，宿主 iframe 已移除（browsing context 已弃）时不得执行本臂
              //（F12 案：外链被 exec 点 gate 弃执行后 resume 臂物化尾随 inline
              // `notifyParent` 脚本，物化点无 k369 gate 无宿主查＝照常执行假红，
              // k380b r3 bs solo 实证）。宿主元素惰性锚定缓存 st.hostElK380b
              //（主文档 qSA('iframe') contentDocument 同一性扫描，首脚本一次）；
              // isConnected === false → 跳过本 stash flush（后续脚本同查同跳，
              // spec 已弃文档无脚本执行点；zz-k380b-f7e J 臂：doc 侧无死信号，
              // 宿主元素是唯一活信号载体）。主文档容器零扫描零路径变化。
              if (st.container && st.container.ownerDocument
                  && st.container.ownerDocument !== globalThis.document) {
                if (st.hostElK380b === undefined) {
                  st.hostElK380b = null;
                  try {
                    var _ifsK380b = document.querySelectorAll('iframe');
                    for (var _ifI380b = 0; _ifI380b < _ifsK380b.length; _ifI380b++) {
                      var _ifDocK380b = null;
                      try { _ifDocK380b = _ifsK380b[_ifI380b].contentDocument || null; } catch (_eIfD380b) { _ifDocK380b = null; }
                      if (_ifDocK380b === st.container.ownerDocument) { st.hostElK380b = _ifsK380b[_ifI380b]; break; }
                    }
                  } catch (_eIfK380b) {}
                }
                try {
                  if (st.hostElK380b && st.hostElK380b.isConnected === false) return;
                } catch (_eHostK380b2) {}
              }
              // 刀k438（wptfyi-dom）：script end tag 处理点微任务检查点——spec
              // scriptEndTagT1Body 序（end tag → perform a microtask checkpoint
              // → prepare the script element）。MO/queueMicrotask 在该窗发起的
              // writer.abort() 到位后，下方 prepare 分类链与执行点 gate 才能拦
              // 住本 script（zz-k438-b 定谳：缺检查点＝script 先跑）。宿主桥缺
              // 席（非 V8 通道）静默跳过＝既有行为。
              // https://html.spec.whatwg.org/multipage/parsing.html#scriptEndTagT1Body
              if (typeof globalThis.__zwPerformMicrotaskCheckpoint === 'function') {
                try { globalThis.__zwPerformMicrotaskCheckpoint(); } catch (_eK438Cp) {}
              }
              // 检查点窗内 abort 已请求（k387 drain 语境延迟收口旗／会话 abort
              // 已判）→spec tokenizer 停于当前 token（script end tag）＝元素已
              // 入树、prepare 不发生（script 不执行）。k387 收口臂（flush 尾）
              // 照常拆除会话；本分支后无尾置语句，提前返回只跳过分类链。
              if (st.k387AbortReq === true || st.abortSeen === true) return;
              // 刀k369（wptfyi-dom）：parser-blocking 外链臂——非空 src 且非 defer
              // 走 s96 取回链（_zwPrepareSrcScript 直呼**已落位原体**——物化产物
              // 恒 handle 域成员过身份门；s341 求值窗推原体身份，体内
              // currentScript.remove() 移真元素＝「Resumed fragment parser after
              // self-removing external <script>」案邻接合并前提；__zwFragNoExec
              // 印只挡引擎插入臂（place 前已印，k356 双执行根除序），不挡本显式
              // 发起——gate 身份/nomodule/for-event/type 门全套生效）。cb 契约：
              // 门挡同步返、取回链尾异步返——两形都经 resume 臂续解析（blocked
              // 置位先于呼出，同步 cb 清旗＋schedule 防重入）。中止面
              // （abort/写拒/收容 detach）经 __zwStreamAbortGate 在执行点判
              //（part03 _zwExecFetchedImpl k369 头）——挂起脚本不执行、buffer 弃。
              // defer 元素入 st.deferQueue（close 终局 task 串行执行——D4/F5 案
              // 「close resolves before defer scripts run」序）。内联臂走既有
              // _p15EvalScripts（k369 加 currentScript 栈窗＋错误上报）。
              // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
              var srcK = '';
              try { srcK = String((liveRun.getAttribute && liveRun.getAttribute('src')) || ''); } catch (_eSk) { srcK = ''; }
              var deferK = false;
              try { deferK = !!(liveRun.hasAttribute && liveRun.hasAttribute('defer')); } catch (_eDk) {}
              var trimK = srcK.replace(/^[\t\n\x0C\r ]+|[\t\n\x0C\r ]+$/g, '');
              // 刀k435（wptfyi-dom）：type essence／async 读——module src/inline
              // 均 defer 语义（close 后每 task 一个）、importmap 走注册面、async
              // 走不阻塞面。essence 按 spec 去首尾 ASCII 空白并小写（type 匹配
              // 大小写不敏感）。
              // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
              var typeK435 = '';
              try { typeK435 = String((liveRun.getAttribute && liveRun.getAttribute('type')) || ''); } catch (_eTk435) { typeK435 = ''; }
              var essK435 = typeK435.replace(/^[\t\n\x0C\r ]+|[\t\n\x0C\r ]+$/g, '').toLowerCase();
              var isModK435 = essK435 === 'module';
              var isImpK435 = essK435 === 'importmap';
              var asyncK435 = false;
              try { asyncK435 = !!(liveRun.hasAttribute && liveRun.hasAttribute('async')); } catch (_eAk435) {}
              // 刀k369 修正（probe 定谳 trace `kick -> gate-async=false -> cb` 无
              // fetch）：_p15Stamp 已盖 __zwFragNoExec（s118 fragment already-started
              // 章），物化入位时 R368 盖 handle 章点把章转移进 run-once 表——k369
              // kick 直用已落位原体撞 already-started 门同步 bail（流脚本全体假红
              // 根因）。流的物化落位是 parser 本体的首次插入（非 JS 侧移动），章
              // 语义不适用；显式发起前摘章＋清非执行性转移标记。fetch 发起臂会重
              // 置 run-once（成功 kick 后 later-move already-started 语义由重置恢
              // 复；bail 面 nomodule 等本就不执行）。defer 队同原体，close 后
              // runDeferC 同撞此门，摘章必须在路由判定前。
              try { delete liveRun.__zwFragNoExec; } catch (_e369fn) {}
              try {
                var _lrH369 = liveRun.__zwHandle;
                if (_lrH369 != null && globalThis._zwRanScripts && globalThis._zwRanScripts[_lrH369]) {
                  delete globalThis._zwRanScripts[_lrH369];
                }
              } catch (_e369ro) {}
              // 刀k435：分类链扩为五臂——importmap 注册臂（inline 体文本交宿主
              // __zwRegisterImportmap 入册，不执行不落尾，part03 刀㊽同语义；
              // 流物化是 parser 首插不走动态插入 prepare，注册面分类臂直挂）；
              // module 臂（src/inline 均入 defer 队——close resolve 后每 task
              // 一个；inline 形带 __zwP15DeferInlineModule 章供 drain 编译求值，
              // 旧形 inline module 走 classic 求值、import 声明静默 SyntaxError）；
              // async 臂（async 覆盖 defer——kick 取回链但不置 st.blocked 不计数，
              // 解析不阻塞，后续 chunk/inline 照常落位；取回完成即执行，load
              // order＝插入序近似——data: URL 近同步取回完成序＝kick 序；abort
              // 面仍挂元素 gate，exec 点 part03 k369 头判 __zwStreamAbortGate）。
              // 旧 parser-blocking 臂/defer 队臂/inline 求值臂行为逐字保持。
              // https://html.spec.whatwg.org/multipage/scripting.html#prepare-the-script-element
              if (trimK === '' && isImpK435) {
                var imTextK435 = '';
                try { imTextK435 = String(liveRun.textContent || ''); } catch (_eImTxK435) { imTextK435 = ''; }
                if (typeof globalThis.__zwRegisterImportmap === 'function') {
                  try { globalThis.__zwRegisterImportmap(imTextK435); } catch (_eImRK435) {}
                }
              } else if (isModK435) {
                if (trimK === '') {
                  try { liveRun.__zwP15DeferInlineModule = true; } catch (_eMimK435) {}
                  try {
                    var _mhK435 = liveRun.__zwHandle;
                    if (_mhK435 != null) {
                      (globalThis._zwRanScripts = globalThis._zwRanScripts || {})[_mhK435] = true;
                    }
                  } catch (_eMroK435) {}
                }
                (st.deferQueue = st.deferQueue || []).push(liveRun);
              } else if (trimK !== '' && asyncK435 && typeof globalThis._zwPrepareSrcScript === 'function') {
                var gateA435 = { off: false, orig: liveRun, doc: null };
                try { gateA435.doc = liveRun.ownerDocument || null; } catch (_eGaD435) { gateA435.doc = null; }
                try { liveRun.__zwStreamAbortGate = gateA435; } catch (_eGa435) {}
                try {
                  globalThis._zwPrepareSrcScript(liveRun, function () {
                    // async 不阻塞：无 blocked resume 面（fetch 完成即执行）
                    if (st.abortSeen) return;
                  });
                } catch (_eKickA435) {}
              } else if (trimK !== '' && !deferK && typeof globalThis._zwPrepareSrcScript === 'function') {
                // 刀k371：gate 捕获元素所属文档（part03 执行点 handle 子树复验
                // 兜底面——facade 换绑后 kick 面 isConnected 假阴，见彼处注）。
                var gateK = { off: false, orig: liveRun, doc: null };
                try { gateK.doc = liveRun.ownerDocument || null; } catch (_eGkD) { gateK.doc = null; }
                // 刀k380b（wptfyi-dom，2026-12-14）：跨文档 gate 捕获宿主 iframe
                // 元素——k371 复验「文档随死查无」前提对 iframe 文档不成立
                //（zz-k380b-f7e J 臂实证：宿主移除后 doc.defaultView /
                // contentWindow / qSA 树全存活，doc 侧无死信号），唯一活信号在
                // 宿主元素本体（主文档树内 engine isConnected boolean 可靠）。
                // kick 时主文档 qSA('iframe') 扫 contentDocument 同一性锚定宿主
                //（低频事件单次扫描）；exec 点 _zwExecFetchedImpl 查
                // hostEl.isConnected === false 即弃执行与 load（F12 案「Removing
                // iframe while stream is blocked on external script does not
                // crash or execute scripts」——k380b r2 实证：无此捕获时 k371
                // 复验在存活树查到脚本 → 移除后照常执行假红）。移除后重插回主
                // 文档的宿主（browsing context 已弃）仍会放行——spec 面另案，语
                // 料无此形。主文档 gate（doc === 主文档）零扫描零路径变化。
                if (gateK.doc && gateK.doc !== globalThis.document) {
                  try {
                    var _ifsK380b = document.querySelectorAll('iframe');
                    for (var _ifI380b = 0; _ifI380b < _ifsK380b.length; _ifI380b++) {
                      var _ifDocK380b = null;
                      try { _ifDocK380b = _ifsK380b[_ifI380b].contentDocument || null; } catch (_eIfD380b) { _ifDocK380b = null; }
                      if (_ifDocK380b === gateK.doc) { gateK.hostEl = _ifsK380b[_ifI380b]; break; }
                    }
                  } catch (_eIfK380b) {}
                }
                try { liveRun.__zwStreamAbortGate = gateK; } catch (_eGk) {}
                var blockedK = { gate: gateK };
                st.blocked = blockedK;
                // k369：s355 排水门豁免计数（门读见 part03 _zwDrainHold355 k369 分
                // 支）——kick 置位、cb 收口递减（sync bail/取回链尾/abort gate.off
                // 各路径的 cb 都经此收口；计数泄漏仅限页级，无害）。
                try {
                  globalThis.__zwP15StreamBlockedCount = (globalThis.__zwP15StreamBlockedCount | 0) + 1;
                } catch (_e369sc) {}
                try {
                  globalThis._zwPrepareSrcScript(liveRun, function () {
                    try {
                      globalThis.__zwP15StreamBlockedCount = Math.max(0, (globalThis.__zwP15StreamBlockedCount | 0) - 1);
                    } catch (_e369sd) {}
                    if (st.blocked === blockedK) st.blocked = null;
                    // 刀k371（wptfyi-dom）：closePend 例外——close 挂起期（sink.close
                    // 置 closePend，k369）resume 仍须 drain（缓冲余段落位＋chunk 内联
                    // 脚本＋defer 队续走→ _p15FinishCloseS 终局；close promise 待此——
                    // 语料 close-waits 族「close() waits for a pending parser-blocking
                    // script and remaining input」判据面）。k370 trickle 实窗后显影：
                    // 旧 `st.closed` 一刀切使 closePend drain 死锁、余段永不落位
                    //（zz-k371 probe 定谳：close 完成而 #after-blocking/#second-chunk
                    // 双缺）。abort/写拒折叠面不变（abortSeen／closed 无 closePend
                    // 仍返——「Pending blocking script must not execute after
                    // rejected write」语义保持）。
                    // https://html.spec.whatwg.org/multipage/scripting.html#html-streaming-methods
                    if ((st.closed && !st.closePend) || st.abortSeen) return;
                    setTimeout(function () { _p15DrainS(st); }, 0);
                  });
                } catch (_eKickK) {
                  if (st.blocked === blockedK) st.blocked = null;
                }
              } else if (trimK !== '' && deferK) {
                (st.deferQueue = st.deferQueue || []).push(liveRun);
              } else {
                _p15EvalScripts([liveRun], inShadowS);
              }
            }
          }
        }
      };
      // 残余子树 op 探测（扫描队列仍指 stash 子树任一 fid——defer 整装到子树
      // op 全处理完的边界；pop 与内容 op 同 payload 时序对齐。F2 序修正双队列
      // 形：本轮回序 scanArr＋次轮 defer 队 scanB）。
      var stashSubtreePendS = function (recQ, scanArr, fromIx) {
        for (var sq = fromIx; sq < scanArr.length; sq++) {
          var pq = scanArr[sq] ? scanArr[sq].p : null;
          if (pq != null && recQ.fids[pq] === true) return true;
        }
        return false;
      };
      // pop 整装（工作清单逐 op 边界调用＝闭标签 token 后最近处理点）：C6
      // sheet 门解旗（pop 清单全量扫——style 弹出＝update-a-style-block 跑点）；
      // stash 按队列 token 序整装。DSR 形 template（shadowrootmode）不整装——
      // 消费面在宿主 sr 字段/SR op 下发（plain 形不入 light 树＝spec consumed
      // 面）。子树 defer：残余子树 op 在本轮回序或次轮 defer 队（p 指 stash
      // 子树任一 fid）不整装——内容先行、边界/尾 flush 收尾。
      var flushStashesS = function (scanA, fromA, scanB) {
        for (var uiS = 0; uiS < popArrS.length; uiS++) {
          var upS = st.liveMap[popArrS[uiS]];
          if (upS) _p15SheetFlagSet(upS, false);
        }
        var deferFl = {};
        for (var fsI = 0; fsI < st.pendOrder.length; fsI++) {
          var fsFid = st.pendOrder[fsI];
          if (popsS[fsFid] !== true) continue;
          var fsRec = st.pendStash[fsFid];
          if (!fsRec) continue;
          // k358：DSR 形 template 整装豁免仅**嵌套**形（宿主活元素可查——SR 观
          // 测面经宿主 sr 字段/SR op 下发）。top-level 形（p＝0 根位——宿主＝
          // 合成根，无活投递面）不豁免：plain template 物化入 light 树（spec：
          // 片段解析器根 html 元素为 would-be host，无 shadow root 附着面——
          // 「a top-level <template shadowrootmode> is inserted as a plain
          // template」钉面）。
          // 刀k438：pend 检查前置重排（DSR 形 stash 的 deferFl 记账经 filter
          // mockHasDsrS 条款恒保留＝行为零漂移），is= 客制化 template parse 期
          // 消费双臂插在其后、豁免门前——C 族臂消费即 continue（stash 出清），
          // 非 is= 形落豁免门/整装臂原序不动。
          var pendAS = stashSubtreePendS(fsRec, scanA, fromA);
          var pendBS = scanB ? stashSubtreePendS(fsRec, scanB, 0) : false;
          if (pendAS || pendBS) { deferFl[fsFid] = true; continue; }
          if (k438TplForPatchS(fsFid, fsRec)) continue;
          if (k438IsDsrAttachS(fsFid, fsRec)) continue;
          if (mockHasDsrS(fsRec.mock) && fsRec.plc && (fsRec.plc.parent || fsRec.plc.foster)) continue;
          flushStashS(fsFid, fromA);
        }
        st.pendOrder = st.pendOrder.filter(function (fidFl) {
          var rFl = st.pendStash[fidFl];
          if (!rFl) return false;
          if (popsS[fidFl] !== true) return true;
          return mockHasDsrS(rFl.mock) || deferFl[fidFl] === true;
        });
      };
      // 逐 op 管线（to 稳定排序——ap op 自带 to＝首 token 序；SR op 无 to 恒
      // 殿后＝close 终轮补发位）。
      // k369：op 走查窗置 parsing 重入门（内联脚本求值中嵌套 write 只累积；
      // 写 sink 在 flush 返回后 drain——D3 案序）。单一尾出口清除（无中途 return）。
      st.parsing = true;
      opsS.sort(function (a, b) {
        var av = (a && a.k === 'SR') ? Number.MAX_SAFE_INTEGER : ((a && a.to) || 0);
        var bv = (b && b.k === 'SR') ? Number.MAX_SAFE_INTEGER : ((b && b.to) || 0);
        return av - bv;
      });
      // k358 F2 序修正：to 序处理＋parent/foster 前向引用 defer 重扫。单序皆
      // 破：walk 序 foster target 后至（T4 探针——span f=301 排在其 foster
      // target table op 之前，target 未建＝span 子树静默丢）；to 序 AAR 重建
      // 父后至（T3 探针——script to=6 先于其 AAR 重建父 b to=8，父查找 miss
      // ＝script 静默丢不执行）。to 序＝token 序（旧批臂同序——foster target
      // 先建）；parent/foster fid 本 payload 后至且未判死者 defer 入次轮（上限
      // 8 轮防病态——AAR/foster 实况 ≤2 轮收敛）；无进展轮＝残余 op 祖先确死
      //（droppedFids 记账：消毒 remove/foster 逃逸/物化失败丢弃面）按 drop
      // 消费出清。
      var inPayS = {};
      for (var ipS = 0; ipS < opsS.length; ipS++) {
        var opIpS = opsS[ipS];
        if (opIpS && opIpS.fid != null) inPayS[opIpS.fid] = true;
      }
      var dropFidsS = {};
      var workS = opsS.slice();
      var passS = 0;
      var procOpS = function (opS) {
        if (!opS) return true;
        // SR op（close 终轮补发——宿主 feed 期已物化、close 物化后 SR 观测面
        // 后至）：视图挂载（own shadowRoot/印记＝shadowRoot 读面 spec 形）。
        if (opS.k === 'SR') {
          var hostSR = st.liveMap[opS.host] || null;
          try {
            // 刀k438：已挂 skip——is= 模板 parse 期 attach 臂（k438IsDsrAttachS）
            // 先至＝close SR op 不重挂（视图重建丢连接记账；payload 内容同源无
            // 观察差）。
            var _srDoneK438 = false;
            try { _srDoneK438 = hostSR != null && hostSR.__zwDeclarativeSR != null; } catch (_eSgK438) { _srDoneK438 = false; }
            if (!_srDoneK438 && hostSR && opS.sr && dsrGateS(opS.sr) && globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
              globalThis.__zwSanBridge.attachSrView(hostSR, opS.sr, false);
              // k358：handle 域注册补章（`_shadowRoots` 注册表——shadowRoot
              // getter part04 trap 读面；工厂域 own 印记对 trap 域读不可见，
              // v5 探针 P6 T1 ATTACH 后 SHADOWROOT=NULL 实证）。
              if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
                globalThis.__zwSanBridge.transferDeclarativeSR(hostSR, hostSR);
              }
            }
          } catch (_eSrOp) {}
          return true;
        }
        // ap op：既有文本增量段（引擎单节点跨 feed 生长——C3 合并自然形；
        // stash 子记录 mock 优先——script/template 开元素期内文本）。
        if (opS.k === 'T' && opS.v === undefined && opS.ap !== undefined) {
          var stRecA = st.pendStash[opS.fid] || null;
          var tnodeA = stRecA ? stRecA.mock : (st.liveMap[opS.fid] || null);
          if (!tnodeA || tnodeA.nodeType !== 3) {
            if (opS.fid != null) dropFidsS[opS.fid] = true;
            return true;
          }
          var _moOldA369 = null;
          var _moVwA369 = null;
          try {
            _moOldA369 = tnodeA.data == null ? null : String(tnodeA.data);
            _moVwA369 = tnodeA.parentNode;
          } catch (_eApOk369) {}
          try {
            if (typeof tnodeA.appendData === 'function') tnodeA.appendData(String(opS.ap));
            else tnodeA.data = String((tnodeA.data || '') + opS.ap);
          } catch (_eApS) {}
          // k369（wptfyi-dom pending-text F1）：同 placeNodeS 合并臂——视图内 mock
          // 文本跨 chunk 增量段补投 characterData（桥接同源；非视图父零成本跳过）。
          try {
            if (_moVwA369 && _moVwA369.__zwTplContentViewSlot === true && _moVwA369.__zwTplMoKey != null) {
              globalThis.__zw_mo_notify_text_parent(null, _moVwA369.__zwTplMoKey, tnodeA, _moOldA369);
            }
          } catch (_eApVw369) {}
          return true;
        }
        // k360 MV op：会话移动重放（引擎 sink 移动账——AAR adoption agency 摘除
        // -落位对与 reparent 批搬移）。真实 DOM 移动派发 CE 反应（spec 移动序＝
        // 前树 disconnect 经 removeChild 面、入位 connected 经 append 面——平台
        // insertAdjacentElement 同形）。p=0 ＝落容器（片段根哨兵——AAR 步 14 公共
        // 祖先位）；目标父 stash＝ scripting/template 开元素期内移动，非 AAR 面
        // （格式元素替换壳），按 drop 记账不 defer 防环。消毒判读不重跑（移动不
        // 是插入——创建 op 已判，spec sanitize 不随移动重触发）。
        // https://html.spec.whatwg.org/multipage/parsing.html#adoption-agency-algorithm
        if (opS.k === 'M') {
          var mvChildS = (opS.fid != null) ? (st.liveMap[opS.fid] || null) : null;
          if (!mvChildS) {
            if (opS.fid != null && inPayS[opS.fid] && !dropFidsS[opS.fid]) return false;
            return true;
          }
          var mvPzS = (opS.p != null) ? opS.p : 0;
          var mvHopS = 0;
          while (mvHopS++ < 64 && st.redirectMap[mvPzS]) mvPzS = st.redirectMap[mvPzS].p;
          var mvParentS = null;
          if (mvPzS === 0) mvParentS = st.container;
          else if (st.pendStash[mvPzS]) {
            if (opS.fid != null) dropFidsS[opS.fid] = true;
            return true;
          } else mvParentS = st.liveMap[mvPzS] || null;
          if (!mvParentS) {
            if (mvPzS !== 0 && inPayS[mvPzS] && !dropFidsS[mvPzS]) return false;
            return true;
          }
          try {
            var mvOldPS = null;
            try { mvOldPS = mvChildS.parentNode || null; } catch (_eMvOgS) { mvOldPS = null; }
            if (mvOldPS && typeof mvOldPS.removeChild === 'function') {
              try { mvOldPS.removeChild(mvChildS); } catch (_eMvRmS) {}
            }
            mvParentS.appendChild(mvChildS);
          } catch (_eMvOpS) {}
          return true;
        }
        var fS = null, pS = 0, fidS = null;
        try { fS = (opS.f != null) ? opS.f : null; } catch (_eOpFS) { fS = null; }
        try { pS = (opS.p != null) ? opS.p : 0; } catch (_eOpPS) { pS = 0; }
        try { fidS = (opS.fid != null) ? opS.fid : null; } catch (_eFidS) { fidS = null; }
        // foster 解位先于物化（丢弃 op 永不物化——inert 断言面 CE 不构造；
        // target 活父非流容器＝流域逃逸静默丢——k356 同制）。target 本 payload
        // 后至且未判死＝defer 次轮（F2 序修正——foster 序 target 先建面）。
        var fosterS = null;
        if (fS != null) {
          fosterS = st.liveMap[fS] || null;
          if (!fosterS) {
            if (inPayS[fS] && !dropFidsS[fS]) return false;
            if (fidS != null) dropFidsS[fidS] = true;
            return true;
          }
          // k358：逃逸判读＝target 仍在流域子树（container.contains）——嵌套
          // target（section>table）本即合法 foster 位（旧 parentNode===container
          // 判读过射＝displaced-foster ×4 红面根因：span f=table 未过门即整子树
          // 丢，script 恢复面连带死——table 未移、ref 未摘）；target 被流内
          // script 移出容器（elsewhere 逃逸形）＝foster 内容弃（insertion-logic
          // 「children ... are dropped ... when the table it was foster parented
          // before is moved」钉面）。
          // https://html.spec.whatwg.org/multipage/parsing.html#appropriate-place-for-inserting-a-node
          var inCtS = false;
          try { inCtS = !!(st.container && st.container.contains && st.container.contains(fosterS)); } catch (_eCtS) { inCtS = false; }
          if (!inCtS) {
            if (fidS != null) dropFidsS[fidS] = true;
            return true;
          }
        }
        // unwrap redirect 链（消毒 unwrap 子级并位——继承被剥元素父/foster 位）。
        var pEffS = pS;
        var fEffS = null;
        var hopS = 0;
        while (hopS++ < 64 && st.redirectMap[pEffS]) {
          var rdS = st.redirectMap[pEffS];
          pEffS = rdS.p;
          if (rdS.f != null) fEffS = rdS.f;
        }
        if (fEffS != null && fS == null) {
          fosterS = st.liveMap[fEffS] || null;
          if (!fosterS) {
            if (inPayS[fEffS] && !dropFidsS[fEffS]) return false;
            if (fidS != null) dropFidsS[fidS] = true;
            return true;
          }
          var inCt2S = false;
          try { inCt2S = !!(st.container && st.container.contains && st.container.contains(fosterS)); } catch (_eCt2S) { inCt2S = false; }
          if (!inCt2S) {
            if (fidS != null) dropFidsS[fidS] = true;
            return true;
          }
        }
        // 父解析（stash mock 优先——script/template 开元素期子级入 stash；
        // liveMap miss＝祖先消毒剔除/移除（remove 面）静默丢——本 payload 后至
        // 且未判死者 defer 次轮（F2 序修正——AAR 重建父先建面）；0＝根位次锚）。
        var parentS = null;
        var stashS = null;
        var refS476 = null;
        if (!fosterS && pEffS !== 0) {
          stashS = st.pendStash[pEffS] || null;
          // 刀k476：streaming 模板内容 op 改道——直接内容子（p＝模板 fid）绕
          // mock 子记录、走常规件 live 落位（parent＝region 父/插入点 ref；
          // 嵌套内容子不经本臂——父内容元素已 live 走 liveMap 链自然解析；
          // foster f 面在上方 fosterS 前置解析域已分流，不受本臂影响）。abort
          // 门沿常规件生效（k387 逐 op 边界＋k354 检查点）＝foster 文本 T op
          // 抛弃语义（「content streamed before the abort stays; the
          // foster-parented text after it doesn't」——M2 定谳面）。
          // https://github.com/WICG/declarative-partial-updates
          if (stashS && stashS.streamTgt) {
            parentS = stashS.streamTgt.parent;
            refS476 = stashS.streamTgt.ref;
            stashS = null;
          } else if (!stashS) {
            parentS = st.liveMap[pEffS] || null;
            if (!parentS) {
              if (inPayS[pEffS] && !dropFidsS[pEffS]) return false;
              if (fidS != null) dropFidsS[fidS] = true;
              return true;
            }
          }
        }
        // 构建 mock（part03 深条目消费体同用——children 缺省空＝扁平形；
        // __zwTo/__zwF/__zwFid/sr 随条目；stash 子级父传 stash mock）。
        // k358：内联 sr 条目先剥（buildFlatOp 深消费体会随建挂载盖印——mock
        // 带印触发 materialize 重建豁免②＝宿主 raw 形无 __zwHandle，transfer
        // 注册缺位；剥后宿主重建引擎注册形，挂载＋transfer 于物化后补）。
        var entryS = opS;
        if (opS.sr) {
          entryS = {};
          for (var skS in opS) {
            if (skS === 'sr') continue;
            entryS[skS] = opS[skS];
          }
        }
        var mockS = null;
        try {
          mockS = (globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.buildFlatOp === 'function')
            ? globalThis.__zwSanBridge.buildFlatOp(entryS, stashS ? stashS.mock : null) : null;
        } catch (_eBldS) { mockS = null; }
        if (!mockS) {
          if (fidS != null) dropFidsS[fidS] = true;
          return true;
        }
        if (stashS) {
          // k329b（wptfyi-html）：根 stash fid 链式解析——k365 原码此变量从未
          // 定义，子记录登记行恒抛 ReferenceError 被吞＝pendStash[子 fid] 永缺：
          // stash 子的**孙辈** op（模板 content 元素的文本/子树、script 开元素
          // 期文本的 ap 续段）p 指子 fid 查表 MISS→defer 两轮后按无进展轮 drop
          // 记账弃（zz-k329b 探针轨迹定谳：span 入槽成功、text 双 MISS 弃）。
          // script 单文本掩蔽（push 已成功、物化照常）；template 两层形暴露
          // （stream-append-positional-pseudo-class-invalidation 语料 Item 文本
          // 丢＝:empty 误命中蓝期望位）。rf 语义＝根 stash fid：父为根 stash
          // 直取其 fid（pEffS 即查表键），父为子记录链其 rf，兜底 pEffS。
          var rootFidS = (stashS.root === true) ? pEffS
            : ((stashS.rf != null) ? stashS.rf : pEffS);
          // 开元素期子级入 stash mock（整装面——part03 深树构建同款直推；子
          // 记录 rf＝根 stash fid，供 ap op 后续增量段寻址＋pop 边界子树
          // defer 探测；根记录 fids 集合同步登记）。
          // k365（wptfyi-dom）：HTML ns template stash mock 子级入 contents 槽
          //（`_zwTplContentKids`——buildFlatOp 起始条目经 _zwMBuildDeepTreeNode
          // 分流臂建槽，streaming 子 op 补推须同槽；直推 childNodes＝raw 物化
          // 消费 light 子级，template.content 空视图＋unwrap light 展开提升＝
          // sanitizer×template 36F 根因①）。foreign ns template＝普通元素同批面
          //（childNodes 直推，分流臂同门）。无槽态（旧形 mock）回落 childNodes。
          // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
          var _k365Sink = stashS.mock.childNodes;
          try {
            if (Array.isArray(stashS.mock._zwTplContentKids)
                && String(stashS.mock.tagName || '').toUpperCase() === 'TEMPLATE'
                && String(stashS.mock.namespaceURI || 'http://www.w3.org/1999/xhtml')
                  === 'http://www.w3.org/1999/xhtml') {
              _k365Sink = stashS.mock._zwTplContentKids;
            }
          } catch (_eK365Sink) {}
          try {
            _k365Sink.push(mockS);
            if (fidS != null) st.pendStash[fidS] = { mock: mockS, root: false, rf: rootFidS };
            if (fidS != null && rootFidS != null && st.pendStash[rootFidS] && st.pendStash[rootFidS].fids) {
              st.pendStash[rootFidS].fids[fidS] = true;
            }
          } catch (_ePshS) {}
          return true;
        }
        // 幂等防重（close 终轮撞已物化——seen 表跨 feed 共享，防御臂零成本）。
        if (fidS != null && st.liveMap[fidS]) return true;
        // 消毒判读（元素/注释/PI——keep 臂属性已滤；unwrap 子级并位 redirect；
        // remove 子级经 liveMap miss 静默丢）。
        if (sanVerdictS && sanOptsS) {
          var vdS = 'keep';
          try { vdS = sanVerdictS(mockS, sanOptsS, st.safe); } catch (_eVdS) { vdS = 'keep'; }
          if (vdS === 'remove') {
            if (fidS != null) dropFidsS[fidS] = true;
            return true;
          }
          if (vdS === 'unwrap' && fidS != null) {
            // k365（wptfyi-dom）：template 目标 unwrap＝contents 子弃非并位
            //（spec the-template-element——template light 树恒无子，
            // replaceWithChildren 取 light 子级展开＝空集弃 contents；redirect
            // 并位臂把后至 contents 子提升到 unwrap 位父＝「escaping template」
            // ＋table 弃双族 24F 根因②）。批臂 sanMockTreeS TEMPLATE hoist 空
            // 集同语义；drop 登记＝子级经 parent-miss dropFids 链静默弃。
            // https://html.spec.whatwg.org/multipage/scripting.html#the-template-element
            var _k365TplUw = false;
            try {
              _k365TplUw = String(mockS.tagName || '').toUpperCase() === 'TEMPLATE'
                && String(mockS.namespaceURI || 'http://www.w3.org/1999/xhtml')
                  === 'http://www.w3.org/1999/xhtml';
            } catch (_eK365Uw) { _k365TplUw = false; }
            if (_k365TplUw) {
              dropFidsS[fidS] = true;
              return true;
            }
            st.redirectMap[fidS] = { p: pEffS, f: (fEffS != null) ? fEffS : fS };
            return true;
          }
        }
        // script/template 整装 stash（R368 盖章链消费完整子树形——文本/contents
        // 先入 mock 后插注册；pop 点物化＝spec 执行点）。fids＝子树 fid 集合
        //（pop 边界 defer 探测键）。
        var tagMockS = '';
        try { tagMockS = String(mockS.tagName || mockS.localName || '').toUpperCase(); } catch (_eTgMS) { tagMockS = ''; }
        // 刀k476（wptfyi-dom）：plain template[for] streaming arm——模板 E op
        // 处理点即 region 解析＋旧内容清扫（spec 语义「The old content was
        // removed when the <template for> start tag was processed」），内容 op
        // 随流逐 op 经 streamTgt 改道进区（常规件 live 落位），pop 点 finalize
        // （k438TplForPatchS streamed 分支）。批物化（k438 pop 点逐 kid
        // materialize）不可达 token 级流语义：foster 重建克隆在 mock 树已粘
        // " x" 文本，abort 抛弃面（A 空壳/TABLE 存活/textContent "1"）任何批序
        // 均给不出＝M2×3 根因 L2。门＝HTML ns＋plain（无 is=——is= 批臂零漂移；
        // is='' 同 k438IsDsrAttachS 视非 is）＋无 sanitize 属性＋无 DSR＋for
        // 命中 marker；marker miss 回退 stash 批臂（mock 惰性形＋close bulk
        // apply 兜底）。刀k594：src 同 sanitize 豁免——k591 template[src] 走
        // DPU 取回消费（sanitize-nested#2/3 铁证：无 attr src 模板落本臂＝
        // start tag 区域初清＋空 inline 内容＋finalize 摘 PI，src 臂 kick 零
        // 触发→waitForElement 悬挂成页 TO）；落 stash 批臂由 close bulk
        // apply 收口。锚死守卫（k354 同源判）：streaming 门触碰活树（region
        // 清扫），锚已死（ref_node 被流内 script 移除——displaced 族）时整段
        // 门不生效——落回 stash 批臂，pop 点 flushStashS k354 判死 abort（批臂
        // 同 trace：不清扫不 patch、write 拒；E op 点批臂本就不设 abort——stash
        // 晚于 k354 检查点，判死发生在 pop）。锚活但中途死＝pop 点判死早于
        // streamed finalize，已随流内容保留（spec abort 语义，M2 同制）。
        // https://github.com/WICG/declarative-partial-updates
        if (fidS != null && tagMockS === 'TEMPLATE'
            && !(_p15AnchorDead && _p15AnchorDead())) {
          var _k476HtmlNs = true;
          try { _k476HtmlNs = String(mockS.namespaceURI || 'http://www.w3.org/1999/xhtml') === 'http://www.w3.org/1999/xhtml'; } catch (_eK476ns) { _k476HtmlNs = true; }
          var isK476 = mockAttrS(mockS, 'is');
          var _k476Plain = _k476HtmlNs
            && (isK476 == null || isK476 === '')
            && mockAttrS(mockS, 'sanitize') == null
            && mockAttrS(mockS, 'src') == null
            && !mockHasDsrS(mockS);
          if (_k476Plain) {
            var forK476 = mockAttrS(mockS, 'for');
            if (forK476 != null && forK476 !== '') {
              var tgtK476 = k438FindMarkerS(st.container, forK476);
              if (tgtK476) {
                if (tgtK476.kind === 'region') {
                  // 区域初清（start 处理点语义——批臂同形清扫，时点前移至
                  // start tag；marker 本体不动，idx/endIdx 同 tick 内无漂移）。
                  // 刀k534：移除循环按 spec prepare-content-patching——①逐节点
                  // parent 非空复检（移除派 pagehide，处理器可变异 DOM）；②被
                  // 移除子树活 iframe 逐个派 pagehide（处理器可 open/write——
                  // counter 置位窗由下③覆盖）；③全程在 region parent node
                  // document 的 throw-on-dynamic-markup-insertion counter 置位
                  // 窗内（pagehide-dynamic-markup-insertion 流式四脸判据面）。
                  // https://html.spec.whatwg.org/multipage/scripting.html#prepare-content-patching
                  // https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html#throw-on-dynamic-markup-insertion-counter
                  try {
                    var kidsK476 = tgtK476.parent.childNodes;
                    if (kidsK476 && kidsK476.length) {
                      var killK476 = tgtK476.endIdx >= 0 ? tgtK476.endIdx : kidsK476.length;
                      var doomK476 = [];
                      for (var jk476 = tgtK476.idx + 1; jk476 < killK476 && jk476 < kidsK476.length; jk476++) doomK476.push(kidsK476[jk476]);
                      var _sd534 = null;
                      try {
                        _sd534 = (tgtK476.parent.nodeType === 9)
                          ? tgtK476.parent : ((tgtK476.parent.ownerDocument) || null);
                      } catch (_e534sdk) { _sd534 = null; }
                      if (!_sd534 && typeof globalThis.document !== 'undefined') _sd534 = globalThis.document;
                      if (_sd534) _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) + 1;
                      try {
                        for (var rk476 = 0; rk476 < doomK476.length; rk476++) {
                          var _dp534K = null;
                          try { _dp534K = doomK476[rk476].parentNode; } catch (_e534dpK) { _dp534K = null; }
                          if (!_dp534K) continue;
                          try {
                            if (typeof globalThis.__zwFireIframePagehideForNode === 'function') {
                              globalThis.__zwFireIframePagehideForNode(doomK476[rk476]);
                            }
                          } catch (_e534phK) {}
                          try { _dp534K.removeChild(doomK476[rk476]); } catch (_eK476cr) {}
                        }
                      } finally {
                        if (_sd534) _sd534._zwThrowOnDynK118 = (Number(_sd534._zwThrowOnDynK118) || 0) - 1;
                      }
                    }
                  } catch (_eK476clr) {}
                }
                var fidsK476 = {};
                fidsK476[fidS] = true;
                st.pendStash[fidS] = { mock: mockS, root: true, plc: { foster: fosterS, parent: parentS }, fids: fidsK476,
                  // 刀k508-r1d：pi＝原锚 start PI——finalize 补摘恒等门凭据
                  //（流内容内嵌 start PI 物化进区后是下一轮 streamed update 重锚，
                  // 与原锚恒等比较才可摘；stream-append-has-invalidation 案）。
                  streamTgt: { parent: tgtK476.parent, pi: tgtK476.pi, ref: (tgtK476.kind === 'region') ? (tgtK476.endRef || tgtK476.pi) : tgtK476.pi } };
                st.pendOrder.push(fidS);
                return true;
              }
            }
          }
        }
        if (fidS != null && (tagMockS === 'SCRIPT' || tagMockS === 'TEMPLATE')) {
          var fidsNewS = {};
          fidsNewS[fidS] = true;
          st.pendStash[fidS] = { mock: mockS, root: true, plc: { foster: fosterS, parent: parentS }, fids: fidsNewS };
          st.pendOrder.push(fidS);
          return true;
        }
        // k354 检查点（op 级物化臂）：判读/stash 分流后、创建前锚复校判死——
        // 锚死后续永不创建（inert 断言面：CE 不构造、img 不装载——「inert
        // document creation」族）；判读剔除/foster 解位丢失 op 不达此点＝临时
        // 位移容忍面（恢复脚本续流，k357 宽容案同制）。
        if (_p15AnchorDead && _p15AnchorDead()) {
          abortS = true;
          return true;
        }
        // 物化（壳 createElementNS/foreign 大小写/DSR/template/script 豁免同形
        // ——k357 壳 ns 臂复用）＋落位＋记账。k360：`np` 旗＝AAR 替换元素延迟
        // 落位（步 17 append M op 承担落位——壳早落位会对其移入子树提前派发连
        // 接反应；创建保持 detached，liveMap 在册供 M 寻址）。
        var liveS = _p15Materialize(mockS, st.container, st.safe);
        if (!liveS) {
          if (fidS != null) dropFidsS[fidS] = true;
          return true;
        }
        if (opS.np === 1) {
          if (fidS != null) st.liveMap[fidS] = liveS;
          return true;
        }
        st.mergedInto = null;
        if (!placeNodeS(liveS, { foster: fosterS, parent: parentS, ref: refS476 })) {
          if (fidS != null) dropFidsS[fidS] = true;
          return true;
        }
        if (st.mergedInto) {
          // 刀k367 A1：合并入前邻 Text——liveMap[fid] 重挂幸存节点（跨 chunk
          // ap op 续写寻址）；孤儿新节点不入 st.inserted（零 childList 记录面）。
          if (fidS != null) st.liveMap[fidS] = st.mergedInto;
          st.mergedInto = null;
          return true;
        }
        st.inserted.push(liveS);
        if (fidS != null) st.liveMap[fidS] = liveS;
        // E op 内联 sr 字段消费（close 终轮补物化宿主的声明式根观测面——独立
        // SR op 同制：视图挂载＋handle 域注册补章；物化时点 mock 无印＝重建臂
        // 正常走引擎注册形，挂载后 __zwHandle 在册）。刀k438：已挂 skip 同 SR
        // op——is= parse 期臂先至不重挂。
        var _srDoneK438b = false;
        try { _srDoneK438b = liveS != null && liveS.__zwDeclarativeSR != null; } catch (_eSgK438b) { _srDoneK438b = false; }
        if (!_srDoneK438b && opS.sr && dsrGateS(opS.sr) && globalThis.__zwSanBridge && typeof globalThis.__zwSanBridge.attachSrView === 'function') {
          try {
            globalThis.__zwSanBridge.attachSrView(liveS, opS.sr, false);
            if (typeof globalThis.__zwSanBridge.transferDeclarativeSR === 'function') {
              globalThis.__zwSanBridge.transferDeclarativeSR(liveS, liveS);
            }
          } catch (_eSrInline) {}
        }
        // C6 sheet 门旗（style 开元素期——pop 清单/close/abort 三路解旗）。
        var tagLiveS = '';
        try { tagLiveS = String(liveS.tagName || '').toUpperCase(); } catch (_eTgLS) { tagLiveS = ''; }
        if (tagLiveS === 'STYLE' && fidS != null) {
          _p15SheetFlagSet(liveS, true);
          st.stylePends.push(liveS);
        }
        return true;
      };
      // 工作清单驱动（F2 序修正执行体）：逐轮 to 序处理＋未解 op 顺延；pop 整
      // 装边界＝闭标签 token 后最近处理点（扫描本轮回序＋次轮 defer 队——stash
      // 子树 op 未处理完的 stash 保持 defer）。
      while (workS.length && passS++ < 8) {
        var nextS = [];
        // 刀k387：逐 op 边界 abortReq 检查——CE 反应（物化步 connectedCallback）
        // 中的 abort 在飞置旗后，下一 op 起全部跳过（「drops text/elements that
        // the current token would insert」——在飞 op 完成即当前 token 尾）。
        if (st.k387AbortReq === true) abortS = true;
        for (var wiS = 0; wiS < workS.length; wiS++) {
          if (abortS) break;
          // 刀k387：op 级 abortReq 检查（内层逐 op 边界）——flushStashesS 内
          // 脚本 eval/CE 反应置旗后，同轮后续 op 立即停机（外层 while 顶检查
          // 只在轮界到达——单轮完跑形检查不到＝probe zz-k387-a1 trace 定谳：
          // ab-defer-armed 后无 loop-top-stop，b 照常落位）。
          if (st.k387AbortReq === true) { abortS = true; break; }
          flushStashesS(workS, wiS, nextS);
          // 刀k387：flushStashesS 返回后复检——abort 在其 stash 脚本 eval/CE
          // 反应内置旗（probe a2 定谳：teardown 已触发而 wiS 位 op 仍落位＝
          // 前置检查对同轮 flushStashesS 内置旗盲）。
          if (st.k387AbortReq === true) { abortS = true; break; }
          // k535：pop 点整装（stash 物化/脚本 eval 的树写）后先 bump——本 op
          // 的 marker 走查/区域清扫须见其结果（模板 op 前的 stash 收口序）。
          _p15ViewBump();
          if (!procOpS(workS[wiS])) nextS.push(workS[wiS]);
          // k535：op 落位/清扫/stash 后视图代际 bump（含 defer 返回——defer 无
          // 树写，多余 bump 无害）。
          _p15ViewBump();
        }
        if (abortS) break;
        // 轮尾 flush（本轮边界未触发的 pop 整装收尾——defer 队仍指 stash 子树
        // 的保持 defer）。
        flushStashesS(workS, workS.length, nextS);
        _p15ViewBump();
        if (nextS.length === workS.length) {
          // 无进展轮＝残余 op 祖先确死（droppedFids 网外孤儿）——按 drop 记账
          // 出清防死循环（子孙 defer 依 droppedFids 同轮判死，一并出清）。
          for (var giS = 0; giS < nextS.length; giS++) {
            var opGiS = nextS[giS];
            if (opGiS && opGiS.fid != null) dropFidsS[opGiS.fid] = true;
          }
          workS = [];
          break;
        }
        workS = nextS;
      }
      // 轮数上限兜底：残余（病态前向引用网）按 drop 记账出清（尾 flush 全量
      // 收口——不再 defer）。
      for (var hiS = 0; hiS < workS.length; hiS++) {
        var opHiS = workS[hiS];
        if (opHiS && opHiS.fid != null) dropFidsS[opHiS.fid] = true;
      }
      workS = [];
      // 尾 flush：feed 窗内已 pop 未整装的 stash（工作清单收口后全量整装——
      // defer 队已出清，无子树 op 残余）。
      flushStashesS([], 0, null);
      _p15ViewBump();
      if (isClose) {
        // close 收尾：EOF 弹栈无观测口（finish 触发 pop 不入清单）——残余根
        // stash 全量整装（DSR 形跳过——宿主 sr 字段/SR op 下发消费）；style
        // sheet 门全量解旗（close＝全样式跑点）。
        for (var cfI = 0; cfI < st.pendOrder.length; cfI++) {
          var cfFid = st.pendOrder[cfI];
          var cfRec = st.pendStash[cfFid];
          if (!cfRec || cfRec.root !== true) continue;
          // k535：环顶 bump——上一 finalize（摘 marker/补丁内容落位）后本环
          // k438TplForPatchS 的 marker 走查须见其结果（多模板 close 序）。
          _p15ViewBump();
          // 刀k508-r2（wptfyi-dom）：streamTgt 残余 stash 的 close 终局改走
          // streamed finalize（摘 marker＋stash 消费、模板不物化）——语料 2/4
          // chunk 形末 chunk 截尾丢 `</template>` 尾 `>`（harness split 为
          // floor(len/n) 均匀 substring，余数恒弃），EOF 词法无法闭模板＝原生
          // 会话 pop 永不发出→k476 stash 带流Tgt 存活到本环。旧路径 mock
          // 物化把路由走内容的惰性空模板落位入树：dpuTplFor 已置形再被 k329
          // bulk apply 二次 region 清＝已随流落位的补丁内容被空内容覆盖抹除
          //（probe T1 终态 `<div> content</div>` 实证）；旗未置形（tag 跨
          // chunk regex 双 miss）＝空模板残留。本臂把截尾形按「已收口」处理，
          // 内容保留、marker 摘除，与 pop 达成路径同语义。abort 门（r1b）／
          // 锚死守卫（k476）由 k438TplForPatchS 自带；返回假（锚死判死）落
          // 下方既有豁免/整装链保持 abort 面。
          // https://github.com/WICG/declarative-partial-updates
          if (cfRec.streamTgt && k438TplForPatchS(cfFid, cfRec)) continue;
          // k358：top-level DSR 形不豁免（同 flushStashesS 嵌套门——plain 形
          // 物化面）。
          if (mockHasDsrS(cfRec.mock) && cfRec.plc && (cfRec.plc.parent || cfRec.plc.foster)) continue;
          // noExec 按册分判：popEof 命中＝EOF 停滞（词法未闭——无 pop 观测口
          // 且仍在栈，spec 不达执行点）；未命中＝词法已闭但 pop 记账缺失
          //（foreign 闭栈 truncate 静默——SVG script 面）→ 仍执行。
          // https://html.spec.whatwg.org/multipage/parsing.html#prepare-the-script-element
          var noExecCf = !!(st.popEofSet && st.popEofSet[cfFid] === true);
          flushStashS(cfFid, opsS.length - 1, noExecCf);
        }
        for (var cpI = 0; cpI < st.stylePends.length; cpI++) {
          _p15SheetFlagSet(st.stylePends[cpI], false);
        }
      }
      // k354 尾判定位（见 postScriptCheckS 注）：冲刷全处理完后锚仍死＋head 尾
      // script 后非空白＝写拒。锚已被恢复脚本复位（临时位移案）＝锚活不判。
      if (!abortS && _p15AnchorDead && _p15AnchorDead()) {
        var lowHPO = (head || '').toLowerCase();
        var scIxPO = lowHPO.lastIndexOf('</script');
        if (scIxPO >= 0) {
          var scGtPO = lowHPO.indexOf('>', scIxPO);
          var tailPO = scGtPO >= 0 ? head.slice(scGtPO + 1) : '';
          if (tailPO.replace(/\s+/g, '') !== '') abortS = true;
        }
      }
      if (abortS) {
        st.parsing = false;
        // 刀k387：drain 期 abortReq＝sink.abort 的延迟收口在飞拆除（abort()
        // 同步臂只置旗不拆——spec「aborting the parser is deferred until the
        // parser returns」；parser 返回＝此处）。session drop／pendStash 出清
        // ／门旗解旗／replaceWrap 摘除／NeuterBlocked（gate.off＋abortSeen＋
        // defer 队弃）全在此补执行——流状态机面（errored/closed reject reason/
        // 后续写拒绝）由 WritableStream abort 臂在 abort() 时已同步完成。
        if (st.k387AbortReq === true) {
          st.k387AbortReq = false;
          st.inDrain = false;
          try { _p15NeuterBlockedS(st); } catch (_eK387nb) {}
          try { _p15LightAbortState(st); } catch (_eK387la) {}
        }
        // k535：abort 收口前 bump——流内已插树（abort 不回滚落位内容）对
        // flush 返回后的视图读可见（缓存视图跨出流窗仍持旧的面）。
        _p15ViewBump();
        return true;
      }
      st.parsing = false;
      // k535：flush 出口 bump——close 终局/drain 尾之后的页面读（chained
      // stream、断言序列化前走查）不落五元盲区。
      _p15ViewBump();
      return false;
    };
    // 逐写体（k348 自 sink write 抽出——原体不动，便于错误臂包裹）。
    var _p15WriteSink = function (st, chunk) {
      if (st.closed) return;
      // 锚定校验先于内容吸收（失效写不进 buffer——close 尾冲刷亦不见失效块；
      // 拒绝经 sink write 返 rejected promise，流 error，语料
      // promise_rejects_dom 断言面）。刀k352：锚失效拒绝打 parser-abort 标
      //（__zwP15ParserAbort）——写拒绝＝parser abort 而非流内容回滚，错误臂
      // 按标分流（见 _p15RejectAbort）。
      if (_p15AnchorDead && _p15AnchorDead()) {
        var deadNameS = _hierEx('stream' + pos.charAt(0).toUpperCase() + pos.slice(1) + 'HTML'
          + (safe === false ? 'Unsafe' : ''));
        deadNameS.__zwP15ParserAbort = true;
        return globalThis.Promise.reject(deadNameS);
      }
      // String 强转即 TT 域外的 WebIDL DOMString 语义：Symbol 抛 TypeError →
      // write promise 拒绝（语料「writing a Symbol」案）；null/undefined/数字
      // 按 String() 文本化（「null undefined」/「345」案）。
      // 刀k352 强转后锚复校：toString 副作用可在转换期拔锚（B6 面「chunk
      // toString() removing ref_node rejects with HierarchyRequestError」8F
      // 根因——旧序仅强转前校验，转换期拔锚漏检，失效块落 buffer 冲刷＝写
      // resolve）。复校拒时转换块不入 buffer（B6 innerHTML 终态钉面——失效
      // 写零落位），同打 parser-abort 标。
      var convS = _p15DomString(chunk);
      if (_p15AnchorDead && _p15AnchorDead()) {
        var dead2S = _hierEx('stream' + pos.charAt(0).toUpperCase() + pos.slice(1) + 'HTML'
          + (safe === false ? 'Unsafe' : ''));
        dead2S.__zwP15ParserAbort = true;
        return globalThis.Promise.reject(dead2S);
      }
      st.buffer += convS;
      // k329（wptfyi-html）：DPU stream 面旗——写入流含 template[for] 时 close
      // 终局 scoped 应用（stream-append-with-template-for 钉面；regex 预门，
      // 无 template 流零开销）。
      // spec: https://github.com/WICG/declarative-partial-updates
      if (!st.dpuTplFor && /<template[^>]*\sfor\s*=/i.test(convS)) st.dpuTplFor = true;
      // 刀k369：blocked 期写只累积（D2 案——resume 后按 buffer 序续解析）；
      // flush 重入窗内写只累积＋置 drainPend（D3 案——内联脚本求值中嵌套 write
      // 落在余下 chunk 之后）。
      if (st.blocked) return;
      if (st.parsing) { st.drainPend = true; return; }
      // 刀k354：mid-flush 锚死（批内 script 位移 ref 后下一 kid 检查点判死）
      // → 该写拒绝同写前/强转后两臂（parser-abort 标 → 错误臂 _p15RejectAbort
      // 轻中止分流；后续写经流 errored 态携 storedError 恒拒）。
      if (_p15Flush(st, false)) {
        var dead3S = _hierEx('stream' + pos.charAt(0).toUpperCase() + pos.slice(1) + 'HTML'
          + (safe === false ? 'Unsafe' : ''));
        dead3S.__zwP15ParserAbort = true;
        return globalThis.Promise.reject(dead3S);
      }
      // k369：重入窗嵌套写在本冲刷返回后续解（D3 序）；blocked 置位（本写含
      // 阻塞 script）时 drain 首查自返。
      if (st.drainPend && !st.blocked) {
        st.drainPend = false;
        _p15DrainS(st);
      }
    };
    // 错误面共享臂（k348）：sink abort 显式臂与 sink write 错误臂（chunk
    // DOMString 强转抛错／锚定失效 rejected promise）收敛到此——拒绝写＝流
    // 中止：closed 置位、已落位节点回滚、铸占位摘除、计数递减。
    // https://html.spec.whatwg.org/#html-streaming-methods ：写拒绝须阻断
    // parser——挂起阻塞脚本不执行、缓冲 markup 不落位（语料
    // stream-html-parser-blocking-script.html D6 断言面）。k348 前 write 错误
    // 臂只经 WritableStream 机制打 rejected promise、状态机不停，首批写已落
    // 位节点残留＝D6 四拒绝案红因；abort 显式臂本就回滚
    // （toStringAbortAndThrow 案独绿）。closed 守卫使「abort 后再抛错」次序
    // （toStringAbortAndThrow 案 abort 与 throw 同步发）幂等。
    var _p15AbortState = function (st) {
      if (st.closed) return;
      st.closed = true;
      // k369：在飞阻塞链中止（gate off——挂起脚本不执行；defer 队弃）。
      _p15NeuterBlockedS(st);
      // k358：流式会话回收（sid 注销——引擎侧注册表随调移除；残余 stash 永不
      // 整装＝buffer 未落位语义；style sheet 门旗全量解旗防悬挂 null sheet）。
      try {
        if (st.session) {
          if (typeof globalThis.__zw_html_stream_drop === 'function') globalThis.__zw_html_stream_drop(st.session);
          st.session = 0;
        }
      } catch (_eSessAb) {}
      st.pendStash = {};
      st.pendOrder = [];
      for (var spAb = 0; spAb < st.stylePends.length; spAb++) {
        _p15SheetFlagSet(st.stylePends[spAb], false);
      }
      // 回滚本流已落位节点（语料「Aborting」案——内容清空）；template contents
      // 面已插的也回滚（流生命周期一致）。
      for (var iAb = 0; iAb < st.inserted.length; iAb++) {
        var nAb = st.inserted[iAb];
        if (!nAb) continue;
        try {
          if (nAb.parentNode && typeof nAb.parentNode.removeChild === 'function') nAb.parentNode.removeChild(nAb);
          else if (typeof nAb.remove === 'function') nAb.remove();
        } catch (_eAb) {}
      }
      // 铸占位同步回滚（Comment/Text 接收者 replaceWith——占位空壳不残留）。
      if (st.wrap) {
        try {
          if (st.wrap.parentNode && typeof st.wrap.parentNode.removeChild === 'function') {
            st.wrap.parentNode.removeChild(st.wrap);
          } else if (typeof st.wrap.remove === 'function') st.wrap.remove();
        } catch (_eAbW) {}
      }
      try {
        if (pos === 'html' && typeof globalThis.WeakMap === 'function' && globalThis.__zwPosStreamCount) {
          var cntA = globalThis.__zwPosStreamCount.get(containerS) || 1;
          globalThis.__zwPosStreamCount.set(containerS, Math.max(0, cntA - 1));
        }
      } catch (_eCntA) {}
    };
    // 刀k352 ReplaceWith 拆壳共享体（close 收尾与轻中止同用——k355 统一模型
    // 后仅 Comment/Text 壳臂有壳；元素臂内容直落 parentS，replaceWrap=false
    // 不进本体）：占位子提升到占位参考位（提升锚=wrapW 自身——对壳稳定，壳
    // 先于 receiver 摘除的时序下与旧 st.self 锚同效）、占位与接收者摘除=
    // ReplaceWith 内容替换目标。原 close 内联体逐字迁出，行为不变）。
    var _p15UnwrapReplaceWith = function (st) {
      var wrapW = st.wrap || st.self;
      var pW = null;
      try { pW = wrapW.parentNode; } catch (_ePw) { pW = null; }
      if (pW != null) {
        var kidsW = [];
        try {
          var ckW = wrapW.childNodes || [];
          for (var iw = 0; iw < ckW.length; iw++) if (ckW[iw]) kidsW.push(ckW[iw]);
        } catch (_eCkW) { kidsW = []; }
        for (var jw = 0; jw < kidsW.length; jw++) {
          // k355：提升锚＝占位自身（wrapW）——元素接收者 call 时已移除
          //（st.self.parentNode=null），旧 st.self 锚必掷 NotFoundError 被吞
          // ＝流内容静默丢弃；wrapW 在父内恒为占位参考位，Comment/Text 接收
          // 者终态同形（占位子提升→摘占位→摘接收者）。
          try { pW.insertBefore(kidsW[jw], wrapW); } catch (_eMvW) {}
        }
        try { pW.removeChild(wrapW); } catch (_eRmW) {
          try { if (typeof wrapW.remove === 'function') wrapW.remove(); } catch (_eRmW2) {}
        }
        if (st.wrap) {
          try { pW.removeChild(st.self); } catch (_eRmW3) {
            try { if (typeof st.self.remove === 'function') st.self.remove(); } catch (_eRmW4) {}
          }
        }
      }
    };
    // 刀k352 pending src-script 探测（D6 五拒绝案判重键——写体已落位的
    // `<script src>` 外链元素；内联 script src 空不命中）。
    var _p15PendingSrcScript = function (st) {
      for (var iP = 0; iP < st.inserted.length; iP++) {
        var nP = st.inserted[iP];
        try {
          if (nP && nP.nodeType === 1
              && String(nP.localName || '').toLowerCase() === 'script'
              && nP.getAttribute && String(nP.getAttribute('src') || '') !== '') return true;
        } catch (_ePs) {}
      }
      return false;
    };
    // 刀k352 轻中止：写拒绝＝parser abort（流终止、未处理输入弃——closed 置位
    // 后 close 幂等 no-op、buffer 永不冲刷）而**非**流内容回滚——B6 面
    //（stream-insertion-logic「chunk toString() removing ref_node rejects」族）
    // innerHTML 终态钉前写内容存活。replaceWith 拆壳保占位不残留
    //（B6-replaceWith innerHTML 无占位钉面）。仅锚失效两臂（写前/强转后复校）
    // 触发。
    var _p15LightAbortState = function (st) {
      if (st.closed) return;
      st.closed = true;
      // k369：在飞阻塞链中止（同 _p15AbortState——轻中止保内容，链面同死）。
      _p15NeuterBlockedS(st);
      // k358：流式会话回收（同 _p15AbortState——轻中止保已落位节点，会话/stash
      // /门旗面同死：parser-abort 后无后续 token，残余 stash 永不整装）。
      try {
        if (st.session) {
          if (typeof globalThis.__zw_html_stream_drop === 'function') globalThis.__zw_html_stream_drop(st.session);
          st.session = 0;
        }
      } catch (_eSessAbL) {}
      st.pendStash = {};
      st.pendOrder = [];
      for (var spAbL = 0; spAbL < st.stylePends.length; spAbL++) {
        _p15SheetFlagSet(st.stylePends[spAbL], false);
      }
      if (st.replaceWrap) _p15UnwrapReplaceWith(st);
    };
    // 刀k352 拒绝臂分流：parser-abort 标记错误（锚失效）且流内无 pending
    // src-script → 轻中止；带 pending src-script 维持 k348 全回滚（D6 五拒绝
    // 案「pending blocking script 不执行、buffered markup 不落位」断言面）。
    // 刀k384（wptfyi-dom）：conversion 错误（Symbol/toString throw，无标）改
    // 轻中止——旧全回滚臂清掉已落位内容，违背 spec parser-abort 语义（写拒绝
    // 终止流、未处理输入弃，已插入节点存活；unsafe 页「abort() while a write
    // that aborts the parser is in flight」案 innerHTML 钉前写内容
    // `<p>a</p>`）。显式 abort() 臂已走轻中止（刀k367 E），本臂对齐。
    // https://html.spec.whatwg.org/#html-streaming-methods
    var _p15RejectAbort = function (st, err) {
      if (err && err.__zwP15ParserAbort && _p15PendingSrcScript(st)) {
        _p15AbortState(st);
      } else {
        _p15LightAbortState(st);
      }
    };
    // 刀k369（wptfyi-dom）：在飞阻塞链中止（abort 显式臂/写拒两收敛臂共用头）——
    // gate.off 置位（part03 执行点判：取回在飞期中止＝脚本不执行——D6 五拒绝案
    // 「Pending blocking script must not execute after rejected write」判据面）
    // ＋abortSeen 旗（resume cb no-op）＋defer 队弃（close-reject 案「deferred
    // script must not execute when close() rejects」判据面）。须在 closed 判后
    // 调（「once closing has started, abort() doesn't abort」——close 挂起期
    // abort 不折链）。
    var _p15NeuterBlockedS = function (st) {
      if (st.blocked) {
        try { st.blocked.gate.off = true; } catch (_eNb) {}
        st.blocked = null;
      }
      st.abortSeen = true;
      st.deferQueue = [];
    };
    // k369 resume drain：blocked 清除后按 buffer 序续解析（D2 案序——blocked 期
    // 写入的 chunk 先于阻塞脚本发起的写；内联脚本求值中嵌套写的 drainPend 段
    // 同循环消费）。持留（未完标签）断环；新 blocked 再断（下一 resume cb 续）；
    // 锚死（flush 返真）记 dead 交 close 终局拒绝（streamBeforeHTMLUnsafe
    // close-reject 案 HierarchyRequestError）。
    var _p15DrainS = function (st) {
      if (st.closed && !st.closePend) return;
      if (st.blocked || st.parsing || st.abortSeen) return;
      // 刀k387：drain 语境旗——resume task 驱动的 flush 不在 write 调用栈内，
      // sink 算法同步调用面（spec：parser-blocking 外链后 parser 从 task 恢复、
      // 「There is no write in progress then」）。abort() 于此语境＝token 粒度
      // 停机（k387AbortReq 延迟收口）；write 栈内 abort（语料 deferred-abort
      // 12 案）维持即时臂零漂移。旗域含 closePend 终局（FinishCloseS 的
      // isClose flush 同属 drain 栈）。
      st.inDrain = true;
      var deadD = false;
      var guardD = 0;
      while (st.buffer && st.buffer.length && guardD++ < 64) {
        var lenD = st.buffer.length;
        var rD = false;
        try { rD = _p15Flush(st, false); } catch (_eDr) { break; }
        st.drainPend = false;
        if (rD) { deadD = true; break; }
        if (st.blocked) break;
        if (st.buffer.length === lenD) break;
      }
      if (st.closePend && !st.blocked) {
        st.closePend = false;
        // 刀k371：close-promise gate settle——blocked 期 close 的 promise 待此
        //（sink close 返 gate，见彼处注）。_p15FinishCloseS 锚死臂 throw
        // HierarchyRequestError：旧形该 throw 逃逸 resume setTimeout＝未捕获
        // 异常＋close promise 永不 settle（before-reject 案挂起形态）；gate 化
        // 后异常转 reject——close promise 判读面与同步 close 臂（sink 直接
        // throw，WritableStream shim processClose 捕获转 reject）逐字同形。
        var gateG = st.closeGate;
        st.closeGate = null;
        try {
          _p15FinishCloseS(st, deadD);
          if (gateG) gateG.resolve();
        } catch (_eFcG) {
          if (gateG) gateG.reject(_eFcG);
        }
      }
      st.inDrain = false;
    };
    // k369 close 终局（close sink 与 blocked resume 汇合点）：k354 锚死（本臂
    // dead 或尾冲刷返真）→ 抛 HierarchyRequestError（close promise 拒绝——
    // streamBeforeHTMLUnsafe「close() rejects with HierarchyRequestError if
    // referenceChild is removed after a pending parser-blocking script」钉面；
    // deferred script 弃——Neuter 已清队）。正常尾＝既有 close 语义逐字（尾冲刷
    // → ReplaceWith 拆壳 → 计数递减）＋defer 队 task 化串行执行（close resolve
    // 后任务——「close() resolves before defer scripts run」D4/F5 案序；串行经
    // cb 链＝in-order，外链 defer 经 s96 取回链执行）。
    var _p15FinishCloseS = function (st, dead) {
      if (dead) throw _hierEx('stream' + pos.charAt(0).toUpperCase() + pos.slice(1) + 'HTML'
        + (safe === false ? 'Unsafe' : ''));
      var rejC = false;
      try { rejC = _p15Flush(st, true); } catch (_eFc) { rejC = true; }
      if (rejC) throw _hierEx('stream' + pos.charAt(0).toUpperCase() + pos.slice(1) + 'HTML'
        + (safe === false ? 'Unsafe' : ''));
      // 脚本执行已挂逐冲刷（close 只冲刷尾批）；模板 contents 永不执行由
      // _p15Flush 门保持。
      // ReplaceWith 拆壳：占位（wrap 或元素接收者自身）子提升到接收者位、
      // 占位与接收者摘除（写体落 placeholder 形态收尾——stream-positional
      // 页终态断言面；Comment/Text 接收者双摘除=ReplaceWith 内容替换目标）。
      // 刀k352 体迁 _p15UnwrapReplaceWith 共享（轻中止同用，行为逐字不变）。
      if (st.replaceWrap) {
        _p15UnwrapReplaceWith(st);
      }
      // k329（wptfyi-html）：DPU stream 面 close 终局——落位树内 template[for]
      // scoped bulk 应用（收集/搜索/清扫域 = 流容器；目标 first-by-tree-order
      // ＝流容器内 marker 先于尾附模板常态）。spec 应用时机 = parser 逢
      // `</template>` 即席；本引擎会话面 close 收口为近语义（语料断言位在
      // close 后——stream-append-with-template-for 钉面）。
      // spec: https://github.com/WICG/declarative-partial-updates
      if (st.dpuTplFor && typeof globalThis.__zwDpuApplyScoped === 'function') {
        try { globalThis.__zwDpuApplyScoped(st.container); } catch (_eK329St) {}
      }
      try {
        if (pos === 'html' && typeof globalThis.WeakMap === 'function' && globalThis.__zwPosStreamCount) {
          var cntC = globalThis.__zwPosStreamCount.get(containerS) || 1;
          globalThis.__zwPosStreamCount.set(containerS, Math.max(0, cntC - 1));
        }
      } catch (_eCntC) {}
      var dqC = st.deferQueue;
      st.deferQueue = [];
      if (dqC && dqC.length) {
        // 刀k435（wptfyi-dom）：close 终局 drain 每 task 一个——spec streaming
        // methods「resolve 后每 task 一个、按流序」。旧 cb 链把下一脚本串在
        // 上一脚本取回链尾（probe 实证 d2 落后整 test tick、与 d1-mt 微任务
        // 排水窗错序）；改形每脚本一层 setTimeout（task 边界），脚本间
        // microtask 自然排水（d1 → d1-mt → d2 → d2-mt 序）。inline module
        // 体（__zwP15DeferInlineModule 章）经 s250 __zw_compile_inline_module
        // 五态契约编译＋求值（part03 动态插入臂同款分支：''→error、'2'/'3'
        // →SyntaxError 报告+load、'1' 空→load、余→native eval 体）。
        // https://html.spec.whatwg.org/multipage/scripting.html#html-streaming-methods
        var runDeferC = function (ixC) {
          if (ixC >= dqC.length) return;
          var elC = dqC[ixC];
          var srcC = '';
          try { srcC = String((elC.getAttribute && elC.getAttribute('src')) || ''); } catch (_eSc) { srcC = ''; }
          var trimC = srcC.replace(/^[\t\n\x0C\r ]+|[\t\n\x0C\r ]+$/g, '');
          var nextC = function () { setTimeout(function () { runDeferC(ixC + 1); }, 0); };
          if (elC.__zwP15DeferInlineModule === true) {
            if (typeof globalThis.__zw_compile_inline_module === 'function') {
              var miTextC435 = '';
              try { miTextC435 = String(elC.textContent || ''); } catch (_eMiTx435) { miTextC435 = ''; }
              var miBaseC435 = (typeof globalThis._zwDocBaseURL === 'function')
                ? globalThis._zwDocBaseURL()
                : ((globalThis.location && globalThis.location.href) || 'about:blank');
              var miRanC435 = '';
              try { miRanC435 = String(globalThis.__zw_compile_inline_module(miTextC435, miBaseC435) || ''); } catch (_eMiC435) {}
              if (miRanC435 === '') {
                try { elC.dispatchEvent(new Event('error')); } catch (_eMiE435) {}
              } else {
                var miSepC435 = miRanC435.indexOf('\u001f');
                var miTagC435 = miSepC435 >= 0 ? miRanC435.slice(0, miSepC435) : '';
                var miCodeC435 = miSepC435 >= 0 ? miRanC435.slice(miSepC435 + 1) : miRanC435;
                if (miTagC435 === '2' || miTagC435 === '3') {
                  if (typeof globalThis._zwReportListenerError === 'function') {
                    try { globalThis._zwReportListenerError(new SyntaxError(miCodeC435), null); } catch (_eMiA435) {}
                  }
                  try { elC.dispatchEvent(new Event('load')); } catch (_eMiL435) {}
                } else if (miTagC435 === '1' && miCodeC435 === '') {
                  try { elC.dispatchEvent(new Event('load')); } catch (_eMiLb435) {}
                } else {
                  // 刀k437（wptfyi-dom，2026-12-18）：跨文档窗绑定求值——刀k380b
                  // classic 臂同形（本文件 973 行先例）：iframe 靶流式 module 体
                  // 落主域 eval 时裸 `window`/`self`/`document` 形参绑定
                  // ownerDocument.defaultView（spec：模块 settings object/realm
                  // 归属 importing document；stream-html-defer-async-script
                  // test4 的 done/mapped 桥与断言面挂 contentWindow——旧形落主
                  // 窗，`window.done.resolve()` 落空 → done 永不决 → Timeout）。
                  // s339 双槽求值窗同步置位（体内嵌套动态 import 的 IIFE 包裹在
                  // 求值时读 `__zwActiveIframeWin`，es_module s339 桥——嵌套模块
                  // 体同落子窗），finally 换回含槽缺席恢复，求值窗零外溢
                  //（_zwCallHandlerSwapBase 同款纪律；刀139 访问器槽 helper 路由
                  // 同形，helper 缺席回落 plain 赋值保 shim 半装态零扰）。
                  // 主文档体 defaultView === 主 window → 既有 native eval 路径
                  // 逐字节零变化。
                  var _odK437 = null;
                  try { _odK437 = elC.ownerDocument || null; } catch (_eOdK437) { _odK437 = null; }
                  var _winK437 = null;
                  try { _winK437 = (_odK437 && _odK437.defaultView) || null; } catch (_eDvK437) { _winK437 = null; }
                  var _xdocK437 = !!(_odK437 && _winK437 && _winK437 !== globalThis);
                  var _pwK437, _psK437, _pdK437, _pwsK437, _pdsK437;
                  if (_xdocK437) {
                    _pwK437 = globalThis.window;
                    _psK437 = globalThis.self;
                    _pdK437 = globalThis.document;
                    _pwsK437 = '__zwActiveIframeWin' in globalThis ? globalThis.__zwActiveIframeWin : undefined;
                    _pdsK437 = '__zwActiveIframeDoc' in globalThis ? globalThis.__zwActiveIframeDoc : undefined;
                    if (typeof globalThis.__zwSwapWindowRef === 'function') globalThis.__zwSwapWindowRef(_winK437);
                    else globalThis.window = _winK437;
                    if (typeof globalThis.__zwSwapSelfRef === 'function') globalThis.__zwSwapSelfRef(_winK437);
                    else globalThis.self = _winK437;
                    if (typeof globalThis.__zwSwapDocumentRef === 'function') globalThis.__zwSwapDocumentRef(_odK437);
                    else globalThis.document = _odK437;
                    globalThis.__zwActiveIframeWin = _winK437;
                    globalThis.__zwActiveIframeDoc = _odK437;
                  }
                  try {
                    if (_xdocK437) {
                      // 本区拼接体 strict 面（part03 同款 var eval 遮蔽在 strict
                      // SyntaxError）——间接 native eval 形与 k380b new Function
                      // 形均免遮蔽（k380b 探针 f7d 实证 Function 编译面免 eval
                      // 门遮蔽）。
                      new Function('window', 'self', 'document', '(' + miCodeC435 + ')')
                        .call(_winK437, _winK437, _winK437, _odK437);
                    } else {
                      (0, globalThis.__zwNativeEval).call(globalThis, '(' + miCodeC435 + ')');
                    }
                  } catch (_miEvC435) {
                    if (typeof globalThis._zwReportListenerError === 'function') {
                      try { globalThis._zwReportListenerError(_miEvC435, null); } catch (_eMiR435) {}
                    }
                  } finally {
                    if (_xdocK437) {
                      if (typeof globalThis.__zwSwapWindowRef === 'function') globalThis.__zwSwapWindowRef(_pwK437);
                      else globalThis.window = _pwK437;
                      if (typeof globalThis.__zwSwapSelfRef === 'function') globalThis.__zwSwapSelfRef(_psK437);
                      else globalThis.self = _psK437;
                      if (typeof globalThis.__zwSwapDocumentRef === 'function') globalThis.__zwSwapDocumentRef(_pdK437);
                      else globalThis.document = _pdK437;
                      if (_pwsK437 === undefined) delete globalThis.__zwActiveIframeWin;
                      else globalThis.__zwActiveIframeWin = _pwsK437;
                      if (_pdsK437 === undefined) delete globalThis.__zwActiveIframeDoc;
                      else globalThis.__zwActiveIframeDoc = _pdsK437;
                    }
                  }
                }
              }
            }
            nextC();
          } else if (trimC !== '' && typeof globalThis._zwPrepareSrcScript === 'function') {
            try {
              globalThis._zwPrepareSrcScript(elC, nextC);
            } catch (_eDqC) { nextC(); }
          } else {
            try { _p15EvalScripts([elC], inShadowS); } catch (_eDqI) {}
            nextC();
          }
        };
        setTimeout(function () { runDeferC(0); }, 0);
      }
    };
    return new globalThis.WritableStream({
      // k348 错误臂：sink write 抛错／rejected promise 先收敛 abort 态（
      // _p15AbortState）再透传原错误——拒绝恒等不变（promise_rejects_* 断言
      // 面），流状态机与显式 abort 臂同收敛。
      write: function (chunk) {
        try {
          var rW = _p15WriteSink(stateS, chunk);
          if (rW && typeof rW.then === 'function') {
            return rW.then(undefined, function (eW) {
              _p15RejectAbort(stateS, eW);
              throw eW;
            });
          }
          return rW;
        } catch (eW2) {
          _p15RejectAbort(stateS, eW2);
          throw eW2;
        }
      },
      close: function () {
        if (stateS.closed) return;
        stateS.closed = true;
        // 刀k369：blocked 期 close 挂起（close promise 待 resume drain——D4 案
        // 「close() does not run the blocked parser synchronously」＋close-waits
        // 族「close promise has not settled while the parser-blocking script is
        // still pending」判据面）；resume cb → _p15DrainS → _p15FinishCloseS。
        // 刀k371：sink close 返 undefined 时 WritableStream shim processClose
        // 以 Promise.resolve(undefined) 提前 settle close promise（k371 probe
        // 定谳：blocked 期 close「已履行」而 #after-blocking/#second-chunk 未
        // 落位）。改返 gate promise，由 drain 终局 settle（成功 resolve／锚死
        // reject HierarchyRequestError）——「close promise has not settled
        // while the parser-blocking script is still pending」真实挂起面。
        // 刀k460s3E1（wptfyi-dom）：延迟条件扩 blocked→blocked||parsing——
        // parser-blocking 外链完成后 parser 从 task 恢复的 drain 窗内（parsing
        // 真、blocked 假），流内 inline script 调 close() 旧形走立即臂＝尾冲刷
        // 吃整余 chunk＋同步 settle，rest script 微任务先于 close settle 序破
        //（reentrancy 页「close() from a streamed inline script after a
        // parser-blocking script」3F：close_settled_at_rest got true）。spec：
        // 流内发起的 close 按序排队于当前 chunk 解析完成后处理（页头注释锚）；
        // closePend 消费链已在（drainS 尾 settle 3245／resume 2490／drain 门
        // 3225），此处只扩入口。rest script 微任务 M 先入队 → drain 尾
        // gate.resolve 的 settle 回调后于 M＝M 读 close_settled 仍假 ✓。
        // https://html.spec.whatwg.org/#html-streaming-methods
        if (stateS.blocked || stateS.parsing) {
          stateS.closePend = true;
          return new Promise(function (resG, rejG) {
            stateS.closeGate = { resolve: resG, reject: rejG };
          });
        }
        _p15FinishCloseS(stateS, false);
      },
      abort: function (reason) {
        // 刀k367 E：显式 abort＝已落位内容保留、仅弃 pending（spec abort 语义；
        // 语料「Aborting」案判据 expected "flushed" + 零 childList 记录——保
        // 内容＋跳过 removeChild 即双满足）。路由 k352 轻中止原语（session
        // drop/pendStash/门旗/replaceWrap 摘除同死，无 inserted 回滚）。写拒绝
        // 分流臂 _p15RejectAbort（k348 全回滚面）与 _p15AbortState 共享臂零触碰。
        // https://html.spec.whatwg.org/#html-streaming-methods
        // 刀k369：EOF 停滞残余 script 物化（D7 案「Abort with an unclosed
        // <script> marks it already started」——abort 后入树＋already-started
        // 印＋零执行；同 D5 close 残余机制，popEofSet 册判 noExec）。混合形
        // （popEofSet 外残余 stash 在册）不物化——abort 面永不执行待整装脚本。
        // 刀k379：k358 持留形补冲刷——未闭 `<script` span 与开标签未完两种 hold
        // 把残余整段滞留 st.buffer（feed 从未发生、session 未建、popEofSet 永不
        // 置位＝k369 臂对 D7 写形恒假，探针 html 空定谳）。abort 时对持留形补
        // close 式冲刷（_p15Flush isClose 吃整 buffer→EOF 终轮 popEof 册→noExec
        // 物化，同 D5 标记语义）；持留 span 定义域内无完整顶层元素（hold 切点即
        // 最后 `<script`/未完 `<` 位）＝D6 尾段不落位零回退；blocked/parsing 期
        // 维持不冲刷（k369 原门）。
        // https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inhead
        var residHoldK = false;
        if (stateS.buffer && typeof stateS.buffer === 'string' && stateS.buffer.length) {
          var bufLowK = stateS.buffer.toLowerCase();
          var ltK = bufLowK.lastIndexOf('<');
          var incomplK = ltK >= 0 && bufLowK.indexOf('>', ltK) < 0;
          var opRtK = bufLowK.lastIndexOf('<script');
          var scriptHoldK = false;
          if (opRtK >= 0 && !(bufLowK.charAt(opRtK + 7) && /[a-z0-9]/.test(bufLowK.charAt(opRtK + 7)))) {
            var gtRtK = bufLowK.indexOf('>', opRtK);
            scriptHoldK = gtRtK < 0 || bufLowK.indexOf('</script', gtRtK) < 0;
          }
          residHoldK = incomplK || scriptHoldK;
        }
        if (!stateS.blocked && !stateS.parsing && (stateS.popEofSet || residHoldK)) {
          var canResidK = true;
          if (stateS.popEofSet) {
            for (var pkK in stateS.pendStash) {
              var rcK = stateS.pendStash[pkK];
              if (rcK && rcK.root === true && !(stateS.popEofSet && stateS.popEofSet[pkK] === true)) {
                canResidK = false;
                break;
              }
            }
          }
          if (canResidK) {
            try { _p15Flush(stateS, true); } catch (_eR7K) {}
          }
        }
        // 刀k387（wptfyi-dom，2026-12-14）：drain 语境在飞解析期 abort＝延迟收
        // 口。spec：parser-blocking 外链后 parser 从 task 恢复，sink 算法在
        // parser 运行中被同步调用——abort 置「fragment parser abort requested」
        // ＝tokenizer 当 token 后停、parser 返回时才收口拆除（「aborting the
        // parser is deferred until the parser returns」）。旗由 flush 逐 op 边界
        // ／整装臂入口消费（停机），flush 出口补执行轻中止拆除（session drop/
        // pendStash/门旗/NeuterBlocked）。write 栈内 abort（流内脚本/CE 反应，
        // 语料 deferred-abort 12 案）不走此臂——旧即时拆除字节不动（语料断言
        // 「the rest of the chunk is still parsed」依赖 flush 对已建结构续跑）。
        // 流状态机面（errored＋closed reject reason＋后续写拒绝）由 WritableStream
        // abort 臂同步完成，本臂返回 undefined 即 abort promise settle。
        // https://html.spec.whatwg.org/#abort-a-fragment-parser
        if (stateS.parsing && stateS.inDrain === true) {
          try { stateS.k387AbortReq = true; } catch (_eK387ar) {}
          return;
        }
        _p15LightAbortState(stateS);
      },
    });
  };

  globalThis.__zwPosHtml = _posHtml;
  globalThis.__zwPosStream = _posStream;
  // 刀k385（wptfyi-dom sanitizer-api 簇）：strict parser-options 审门导出——
  // part13（Document.parseHTMLUnsafe 包装）／part14（HTMLElement.prototype
  // setHTMLUnsafe plain 臂）／part03（ShadowRoot.setHTMLUnsafe own 臂）消费。
  // 返回 { options, viaPolicy }（k342 通道化契约）；unvetted 需审面＝违规派发
  // ＋TypeError（Gap A 补面）。跨 part 只走 globalThis 契约（part15 为链尾件，
  // 消费方在页面期调用——装配序无关）。
  // https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
  globalThis.__zwPosVetParserOptions = _processOptions;
  // 刀k301（wptfyi-html）：物化域导出——document.write 隐式写流会话臂（
  // part15b-docwrite-session.js）消费 op 物化（无柄 mock 重建/脚本豁免①/模板
  // raw 豁免③/text-comment 落域机制同源复用，不再副本 part15 闭包体）。
  // safe=false 调用形＝unsafe 流语义（script 容器 text kid 照常落域）。
  globalThis.__zwP15Materialize = _p15Materialize;
})();
