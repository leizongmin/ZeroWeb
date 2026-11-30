# 刀111 XPath 1.0 求值器——domxpath 双臂电池判读

**日期**：2026-12-01（UTC）
**判读席**：k111（双席并发，兄弟席 k110 刀110' DOMParser 电池在飞——本电池仅 domxpath 单腿短窗，构建错峰）

## 提交与字节绑定

| commit（rebase 后） | 内容 |
|---|---|
| `227a4e23e` | part06 内核替换（1705–2017 → 1046 行完整求值器）＋三接线 resolver 贯通＋part16 槽守卫＋part01 rev bump＋R2981 断言更新 |
| `24cfbeb15` | runner report-only completion 盲区修（crash 页 harness 占 report 标签位） |
| `04afd78d3` | 追补：NameTest ASCII 折叠限 HTML ns＋xmlns 排除＋伪 Attr ns 推断 |

B 臂终版二进制 md5 `1bcdf0773aa76816237af4a369061710`（构建于 04afd78d3 树态，rebase 字节恒等——HEAD blob md5 0a425779 与工作树核对一致）。

## 双臂

- **A 臂（基线）**：`/tmp/k110-armA.bin` md5 `c95b1071`（e1177817b 基线，k110 兄弟席 A 臂只读复用）＝ **26P/100F/1T**——与 k109 八腿实测 domxpath 腿（26P/100F/1T）逐字节锚恒等。
- **B 臂（刀111）**：`./target/release/zero-wpt-runner` md5 `1bcdf077` ＝ **64P/62F/1T**。

发射纪律：脚本内嵌 exec 前 md5 断言（首射 B 臂被 stale WANT 拦下 ABORT——发射窗 target bin 被本席 crash 修复重建换字节，断言按设计工作；修正 WANT 后重射）。

## 判读（multiset comm）

- ΔP = 64−26 = **+38**；ΔF = −38；ΔT = 0；**FIXED=38 ADDED=0**——算术闭合、零回归。
- FIXED 分布：resolver-callback 6 / text-html-elements 5 / booleans 5 / result-iterateNext 4 / text-html-attributes 3 / resolver-non-string 2 / lexical-structure 2 / fn-normalize-space 2 / 其余 fn-* 单条。
- **T=1（xml_xpath_runner.html）为刀前既有慢页**（k109 同 Timeout），非本刀引入。
- 通过率 20.8% → 51.6%（64/125 页面窗口，页预算窗内）。

## 判读驱动迭代（B 臂 v1→v3）

1. **v1（55P/71F，ADDED=7）**：text-html-attributes 大小写谱——全 lower 兜底错配 SVG（@refx 命中 refX、@Id 命中 foreign id）。修：ASCII 折叠限 HTML 命名空间（DOM L3 XPath 附录 C）。
2. **v2（62P/64F，ADDED=1）**：ASCII-only 折叠（JS toLowerCase 是 Unicode 折叠降 Ä→ä，nonÄsciiattribute vs nonäsciiattribute 必须不匹配）＋ xmlns 声明排除（data model §5）＋ 伪 Attr ns 推断（adjust-foreign-attributes 固定表）。
3. **v3（64P/62F，ADDED=0）**：终态。

## 附带收编

- `xpath-evaluate-crash.html`（orphaned Attr ctx 六表达式）：刀前 Fail（旧内核不认 ancestor::*）→ 刀后曾 Timeout（runner completion 盲区）→ `24cfbeb15` 修后 Pass。orphaned Attr 本体引擎面经 Rust probe 核验无环无卡（ancestor 链 parentNode=null 正常终止），临时 probe 测试已删（WPT 页即常驻回归）。
- R2981/R2990 Rust 双绿（追补后复跑确认）。

## 判读后追修：刀111' 残簇收口（64P→110P，+46 零回归）

判读当日离线解剖（Rust probe 二分）三族根因一次收口（commit `472aca55a`，bin `2024d9e7d8e67c9b4dc680f0dbb298a5`）：

1. **node-set 去重同键并 1**：静态真 DOM 上 `count((./span)[1])=1` 等 5 表达式全对——求值器无辜；innerHTML 动态注入产物上 `count(*)=1`（应 5）复现页面 Fail。`_zxKey`（dedup 身份键）元素分支 = `'e:' + (n.__zwSelector || '')`——innerHTML host-handle 产物 wrapper **全部无 `__zwSelector` 标**，5 个兄弟键同空串 → 去重并成 1。修：`_zxKey` 四分支缺标 fallback WeakMap 对象身份键。
2. **detached doc evaluate 面**：`_makeDetachedDocument` 产物（implementation.createDocument/createHTMLDocument）无 evaluate/createExpression/createNSResolver——Document.prototype 兜底三方法（R179 形，own 缺席才 define）；DOMParser `_zwParsedDoc` 薄产物走 own 直挂＋globalThis 桥交付内核（刀110' 原型桥净负教训在案）。
3. **无前缀 NameTest null ns 限定＋文档语境 fold**：无前缀名不取 default ns（XPath 1.0 §2.3——`//path` 对 SVG 期望 []，判据直接钉死）；ASCII 折叠仅限 text/html 语境（XML doc 的 xhtml ns 元素不被无前缀错配——different-document 判据 `//html` 期望 [] 根因）；伪 Attr plain 对象无 ownerDocument 沿 ownerElement 读（v4 ADDED=3 回归根因，v5 收敛）。

### 判读迭代

- **v4（bin `c8a36eaf…`，107P/19F/1T）**：FIXED=46 REMAIN=16 ADDED=3——ADDED 全落 text-html-attributes @attr 折叠（伪 Attr od 取径断），同窗修。
- **v5（bin `2024d9e7…`，110P/16F/1T）**：**FIXED=46 ADDED=0 零回归**，ΔP+46=−ΔF 闭合；通过率 51.6%→88%（110/125 窗）。
- FIXED 分布：fn-id 8＋expression-different-document 8＋evaluator-different-document 8＋fn-lang 6＋numbers 5＋expression-cross-realm 4＋booleans 2＋predicates/fn-substring/fn-starts-with/fn-concat/text-html-elements 各 1。
- 提交域复验：rebase 后重建 bin md5 与 v5 恒等（cargo fingerprint 判 HEAD 树源码与判读域逐字节一致）。

### 常驻回归（与修复同提交）

- `test_xpath_node_set_dedup_r5440`（part11.rs，静态+innerHTML 双形态去重断言）
- `test_xpath_detached_doc_and_ns_r5441`（part11.rs，detached doc evaluate 三判据形＋null ns 限定＋SVG 前缀/无前缀对）

### 残簇 16F（刀113' 收口面）

resolver 簇 8（callback-interface 4＋non-string-result 4——whatwg/dom#1199 决议形：abrupt→report error 事件→NAMESPACE_ERR；resolve 时机在步首非 per-node）＋evaluator-cross-realm 4＋fn-lang ko 1（U+212A Kelvin sign——JS toLowerCase 降 K 到 k，lang 比较须 ASCII-only fold）＋elements-parents-of-attributes 1＋node-sets 1＋Throw-invalid-prefix 1（DOMException code 14 形）。

## 刀113'：残簇 16F 收口（代码级判读，电池判读挂后）

五簇根因 → 修复映射（part06 为主刀面，part05/part03 各一）：

1. **resolver 协议形（8F＋Throw-invalid-prefix 1F）**——whatwg/dom#1199：resolver abrupt（call/getter/apply 三形）→ report the exception（`window.reportError`，error 事件 `event.error` 原值透传）→ 抛 `DOMException('NamespaceError')`。修 `_zxResolveNs` 全重写＋`_zxReportEx` helper。两处既有误形一并修：`_zxNsError` name 传 `'NAMESPACE_ERR'`（legacy 常量名）查 code 表 miss → code=0，改现代名 `'NamespaceError'` 自动落 code=14＋R209 实例常量；`String(Symbol())` 实证走 String 构造器特例返回 `'Symbol(x)'` 不抛 → 显式 `typeof ret === 'symbol'` 分支 report TypeError＋NSE，其余保 String()（object hint-string 顺序 toString 先于 valueOf）。
2. **evaluator-cross-realm（4F）**——子 window 字面量（part05）转发清单无 XPath 三件套，`new iframe.contentWindow.XPathEvaluator()` = new undefined。修：`XPathEvaluator/XPathExpression/XPathResult` 三构造器转发（单 realm 近似直接引主 window；XPathNSResolver 不转发——callback interface 无常量无接口对象，与 Chrome window 面一致）。
3. **fn-lang ko（1F）**——`toLowerCase()` 是 Unicode 全折叠，U+212A KELVIN SIGN 降 'k' → lang("ko") 假命中。修 `_zxLangLower` ASCII-only fold（charCode 65-90 → +32），want/lv 双侧换用。
4. **elements-are-parents-of-their-attributes（1F）**——伪 Attr plain 对象无 parentNode，XPath 1.0 data model §5.1 属性节点父＝ownerElement。修 `_zxParent` 一处（parent/ancestor/ancestor-or-self/preceding/following 轴＋`_zxKey` 全域受益）。
5. **node-sets docEl innerHTML（1F）**——detached doc 双内容表示（bodyHtml 字符串 vs childNodes 视图）下 docEl 字面量旧无 innerHTML 面，赋值落死 plain own prop（树零变化）。修 part03 docEl 定义补访问器对：setter 路由 bodyHtml 管线＋失效 `_tree`/query wrap 缓存，getter 保 verbatim 回读契约。

### 刀111' 回归暴露三修（dom 腿 ADDED=10 归因，part06）

- Document.prototype 三方法（evaluate/createExpression/createNSResolver）描述符 `enumerable:false` → `true`（WebIDL operation 形，idlharness 6F）。
- evaluate 补 arity 门（零参旧穿 SyntaxError，WebIDL 期望 TypeError，2F）。
- XPathExpression.prototype.evaluate 补品牌检查（`instanceof _k94Xpe`；sloppy this=null 归一 globalThis 旧静默穿透，2F）。

### 常驻回归（与修复同提交，守卫入口 4/4 绿）

- `test_xpath_resolver_protocol_r5442`（part11.rs）：null 返值→NSE:14、callable/getter abrupt→report 原值＋NSE、symbol→TypeError report＋NSE、not-callable→同、null resolver→NSE、number 0→"0" 合法绑定。
- `test_xpath_k112_faces_r5443`（part11.rs）：@foo/parent::* ownerElement 身份、lang U+212A 语料形（elx ctx＋相对 lang()）双向、detached docEl innerHTML 落树、union 双身份、三方法 enumerable、evaluate 零参 TypeError、XPathExpression this=null TypeError、createExpression 产物消费。

### 判读挂账

- domxpath 电池 B 臂对 v5 基线（110P/16F/1T，bin `2024d9e7…`）：预期 FIXED≈16 ADDED=0；待兄弟席 k112 电池静默窗后发射（错峰纪律）。
- dom 腿复验：idlharness 10 ADDED（enum/arity/brand 三修面）应回收，对 k110A 基线 F 集恒等。

## 遗留

- DOMParser `_zwParsedDoc` 薄产物 `//u` 全局搜索遍历 gap：probe 实证 thin doc 上 `//u` 找不到元素（K:u=null）而 ctx=documentElement.firstChild＋相对表达式正常（语料 fn-lang/elements-parents 实际消费后者形，本刀不受影响）。语料不消费，挂账观察；若后续语料出现全局搜索形再立项。
- dom 腿回归验证（XPath 直接页 + idlharness 面）：待兄弟 k112 电池静默窗后单臂 B 判读（挂下一步）。

