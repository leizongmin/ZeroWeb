# 刀80 · IDL 接口原型面系统性挂载 — 收账（s10k91）

日期：2026-11-29
刀体 commit：`6eb3df80f`（feat(engine) 刀80，rebase 前号 `2cf8be507`，字节恒等）
域内二进制：release runner md5 `fcf62c990602`（`6eb3df80f` 域；rebase mtime bump 触发内容恒等重建，md5 从 `74a752dc80ddd0eb` 漂移后现锚重录——同源重建 md5 漂移再证，判读一律绑现测 md5）
刀80b 修复域二进制：`ab5e298f27d1`（`5f793b4fa` 域，见文末刀80b 节；chain80 重发射 expect 即此锚）

## 刀面（5 文件，+512 行）

| 文件 | 职责 |
|---|---|
| `part16-idl-table.js`（新，+46） | pinned dom.idl+fullscreen.idl（@31597693）一次性生成 37 接口成员表：属性/操作/常量/静态操作/cb 字段，webidl2 与 idlharness 同源解析 |
| `part16-idl-proto.js`（新，+228） | 表格泛化臂：cb 接口不创建接口对象；非 cb 缺席接口最小构造（Illegal constructor＋null-proto prototype＋ctor relink）；常量形覆写 `{w:false,e:true,c:false}`；静态操作挂载；属性/操作路由转发（in-flight WeakSet 防重入，读 `this[name]` 落既有供给面）；IDL inheritance ctor/原型双层 relink；`__zwHasIdlProtoFace` 链走查钩 |
| `part16-interface-proto.js`（新，+214） | lead 臂：Node/Event/NodeIterator/NodeList 四接口手工路由转发＋接口对象/原型槽冻结三 false＋NodeFilter/XPathResult 常量臂 |
| `part05.js`（+6） | proxy has trap 迟绑落查：`__zwHasIdlProtoFace(proxy, prop)` 命中即 true（`in` 原型面，B7 SVG 走查同款） |
| `js_dom_bridge.rs`（+18） | 三文件拼接接入（序 table→proto→interface-proto） |

双席合流形：lead 文件为同 session 前并发轮遗留产物，撞号三查收编定谳（账本 [s10k91-knife80-dual-convergence]）。

## solo 判读（any.js，bin `fcf62c990602`）

- **277P/480F/757 行，3/3 轮行级恒等**（`comm -3` 零差），rc=2 常态形。
- 对刀79 基线 any.js（202P/555F）：**75F→75P 对称翻转，零回归**（旧电池行集 comm：fixed 75 全 Fail、new 75 全 Pass，无第三类行）。
- 75 行修复族谱：NodeFilter 常量 16（表字符串字面量缺陷修复）＋ XPathResult 常量 10（对象形常量臂）＋缺席接口存在性/原型成员面 49（XMLDocument/CDATASection/StaticRange/XPathEvaluator/XSLTProcessor/MutationObserver/HTMLCollection 等约 30 接口）。
- 修复中断言 `but got (string)` 清零。

### 字符串常量缺陷（本轮发现并修复）

成员表常量存十进制字符串字面量（`"1"`/`"4294967295"`），泛化臂 4 个写点初版原样写入 → 覆盖 part06 数值常量且 `assert_equals` 按类型判等必败。修复＝写点 unary `+` 数字化（表生成面保持字符串防溢出歧义）；对刀79b 净形 solo 复测 +30P/−30F（247/510→277/480）。

### 「非确定性竞态」证伪定谳（两二进制）

首轮 solo（233P/524F，NodeFilter/XPathResult 26 行函数形态漂移）曾被疑运行时竞态。实证定谳**两二进制**：该轮构建行 `Compiling zero-engine`（01:43 fresh）且日志定稿 01:43:33，早于 `part16-idl-proto.js`/`bridge.rs` 终稿 mtime（01:48:17/01:48:22）——跑的是草稿期字节；终版二进制 5/5 轮全 clean（含换 md5 重建轮）。判读教训：fresh 构建轮先核构建行与源文件 mtime 时序，再谈运行时非确定性；单次 fresh-build 观测不可与 cached 二进制观测混桶。

## 刀80b · 委托自环修复（commit `5f793b4fa`，bin `ab5e298f27d1`）

刀80 终版二进制下 window 语料两 variant 页 setup 回调第 3 步 `xmlDoc.createElementNS(null,'test')` 抛 `TypeError: Illegal invocation` → `add_objects` 不可达 → 实例相全失（include 613→截断、exclude 1299→618 行），canonical 电池不可判读。stack 直抓定谳（ZZ-stack 探针，测试名嵌结果法）：

```
at _k80Guard (<anon>:182113)          ← lead 守卫 in-flight 分支
at desc.set  (<anon>:182163)          ← routed setter 自再入（同函数）
at desc.set  (<anon>:182164)          ← routed setter 委托行
at Document.createElementNS (<anon>:69695)  ← part03:32081 e2.nodeValue=null
```

**根因**：裸素树对象（detached/XML face 的 `_zwMEl` 元素，非 proxy）无 own 成员访问器，`[[Set]]` 链走查命中 Node.prototype 上刀80 新挂的 routed setter → setter 委托 `this[name]=v` → [[Set]] 再走链 → 再次命中自身 → 初版 in-flight WeakSet 把合法委托自环判成重入 Illegal invocation。ZZ-proxy 探针证 proxy 域 [[Set]] 恒走 set trap（routed 访问器对 proxy 不可达）＝routed 面唯一受众是裸素树＋原型面直访。

**修复**（双文件同构，lead `_k80DefAcc`＋泛化臂 `_defAcc`）：in-flight 换 (o,name) 粒度 WeakMap 委托回环检测——回环＝裸域无更近供给：getter 返 undefined、writable setter 落 own 数据槽（刀79 前 plain 域语义）。第二处回归一并修：readonly routed 补 own 槽 setter（初版 acc-set 形把 shim detached/XML face 闭包对裸元素的 ownerDocument/tagName/nodeName 等 own 写契约 sloppy 静默吞掉）。

**判读**：
- setup 探针 16 步全通（step3 createElementNS／step4 setAttribute 崩点解除）；ZZ-setup2 真 setup 回调复刻 `add_objects-ok`。
- solo window include=Node **320P/293F/613 行**、exclude=Node **445P/854F/1299 行**——行数精确恢复刀79 基线（613/1299），对刀79 池 **+243P 对称翻转**（210→320、312→445）。
- solo any.js **282P/475F** 对刀80 终版（277P/480F）净 **+5P/−5F**：F→P 6 行＝XPathEvaluator/XPathExpression/XSLTProcessor 接口原型对象族（M1 父继承原型＋null-proto 修复增益）；P→F 1 行＝AbortSignal.onabort proper-type（must-inherit 族，刀81 census 跟踪）。
- 探针页发射前已删（电池 enumerates 全语料目录，zz 污染防复发）。

## chain80 canonical 电池（终判，bin `391912d0872e`＝刀80c `b2f166ad3` 域）

首射（expect `ab5e298f27d1`）san 778 恒✓／dom 池 solo 恒✓ 但 Range-insertNode/Range-surroundContents 各 1840F 回归✗（刀80c 缺席）／tt FT 名册恒✓／ref rc=0✓——判 FAIL 后刀80c 落树重射。终判四腿：

| 腿 | 结果 | 门 |
|---|---|---|
| san | 778 行，与刀79 基线**逐行恒等** | ✓（rc=2 常态形） |
| dom | **58,756P / 1,632F / 0T**（刀79 canonical 58,103P/1,955F/6T：ΔP+653＝池+323＋Range-mutations 族截断解除+330〔replaceData+200/dataChange+130〕；ΔF−323 全部池对称；ΔT−6；其余页 \|ΔP\|≤30 恒等） | 旧 F 名册 **10 键逐行恒等**✓；池三页与 solo 逐字节恒等（any 282/475＋include 320/293＋exclude 445/854＝1047P/1622F/2,669 行，对刀79 池 724P/1,945F **+323P/−323F 对称**）✓；Range 两页 1840P×2 刀79 恢复✓ |
| tt | 2,288P / 14F / 18T，F·T 名册与刀79 逐行恒等 | ✓ |
| ref | rc=0 | ✓ |

chain80 收付账：首射 ABORT（leaf -9 短杀）1 次＋判读 FAIL 重射 1 次＋本次终判——3 次发射均逐腿 bin md5 断言零漂移。

### 电池池对刀79 分解

| 页 | 刀79 | 刀80c | Δ |
|---|---|---|---|
| any.js | 202P/555F | 282P/475F | +80P/−80F |
| window?include=Node | 210P/403F | 320P/293F | +110P/−110F |
| window?exclude=Node | 312P/987F | 445P/854F | +133P/−133F |
| 池合计 | 724P/1,945F | **1,047P/1,622F** | **+323P/−323F** |

## 刀80c · 补装门 routed 占位透明（commit `b2f166ad3`，bin `391912d0872e`）

刀80b 后 canonical 电池唯一回归：Range-insertNode/Range-surroundContents 两页各 **1840F**（刀79 各 1840P）。iframe 双文档（actual/expected）判据经 common.js `setupRangeTests`，其 `paras[5].append('9012')` 调用（R207 注释明言的建门用例）撞 Illegal invocation（stack 帧位 181884＝泛化臂 `_defOp` route-marked throw，receiver 类型标签 HTMLParagraphElement）。根因＝shim 惰性补装门家族以 `if (!x.member)` 判缺——刀80 routed 占位转发 truthy 使门假、真功能实现被跳过补装；proxy 域 trap 先行不受影响（主文档探针恒过）＝回归面精确限于惰性补装依赖的 raw/iframe-face 节点。

修：13 处补装门条件补 `|| x.__zwK80Route === true`（占位不等于有实现）——part05 R207 三门＋part03 R515 五门＋R366 ShadowRoot 两门＋R139 Text.dispatchEvent 门＋`_lqcNamedNames` getAttribute 门；part03:11837 Node.prototype.remove 门经链核证非盲（routed remove 落 Element/CharacterData 层不在该读路径）不 patch。判据教训：**`if (!x.member)` 的语义是「无实现」，原型占位不是实现**——后续新增 routed 名须审全部同型门（挂账学习条目）。

刀80c 验证：Range 两页 solo 各 1840P/0F（rc=0 刀79 恢复形）；idlharness 三页 solo 与刀80b 逐字节恒等＝patch 对 idl 原型面零扰动。

## 当前 480F 失败形态 census（刀81 侦察，solo any.js 域）

〔刀80b 注：census 域为刀80 终版 480F 快照；刀80b 基线 475F（−6 原型对象族＋1 onabort proper-type 入 must-inherit 族），结构占比不变，刀81 侦察以此表为底按 475F 折算。〕

| 形态 | 条数 | 说明 |
|---|---|---|
| operation 行 | 181 | 成员路由已挂但 arity/行为/返回面缺口 |
| attribute 行 | 130 | 同上属性面 |
| constant 行 | 54 | 原型常量 enumerable 断言（留档已知偏差 ⑥/⑧：R3046 for-in 零进钉 vs idlharness enumerable:true）＋cb 接口对象形缺口 |
| must-inherit | 34 | Event/CustomEvent 实例成员 proper-type 面（16+16 集中） |
| 接口对象存在性/性质 | 32 | 含 NodeFilter/XPathNSResolver cb 函数形缺口（method-like 无 prototype 槽） |
| 原型 face | 25 | XPathResult/XSLTProcessor null-proto prototype 面等 |
| calling | 7 | EventTarget add/removeEventListener arity 面 |
| other | 17 | isTrusted own property、Stringification 等 |

刀81 候选：Event/CustomEvent must-inherit proper-type（32 行集中面）；cb 接口对象 method-like 函数形（NodeFilter +22 潜面）；oper/attr 行为面（311 行，需逐接口路由质量提升）。

## 挂账（刀80b 候选面）

- XPathResult 保持对象形（换函数形丢 part06 evaluate 常量引用＝回归风险），a/o 成员面未挂。
- enumerable 偏差 206F 留档（刀80 收敛取 R3046 钉优先）。
- cb 接口对象 method-like 函数形未升级（NodeFilter interface-object 行仍 F）。
- 缺席接口 ctor 语义逐接口核（FIXME 在码）。

## 判读脚本与原始日志

- solo：`/tmp/k80-solo-fix{,2,3}.log`（3/3 恒等 277P/480F）；行集 `/tmp/k80-fix.rows`
- 修复集：`/tmp/k80-fixed.rows`（75F）vs `/tmp/k80-newf.rows`（75P）
- 两二进制定谳链：`/tmp/k80-solo-any.log`（01:43 草稿轮）＋ `/tmp/k80-solo-run{2,3,4}.log`（cached 轮）
- 刀80b solo：`/tmp/k80b-window1.log`（include 320/293＋exclude 445/854）、`/tmp/k80b-any1.log`（282/475）；行集 `/tmp/k80-base.st.rows` vs `/tmp/k80b.st.rows`（comm 10 行：6 F→P＋1 P→F 对账闭合）
- 探针链（已删页，日志留档）：`/tmp/zz-k80w{8,9,10,11}.log`（ZZ-stack stack 定谳／ZZ-rawdoc／ZZ-proxy）、`/tmp/zz-r80-1.log`＋`/tmp/zz-ifr{,2,3}-1.log`（Range/iframe 面：setupRangeTests throw stack＝刀80c 定谳链）
- 刀80c solo：`/tmp/k80c-rin1.log`＋`/tmp/k80c-rsc1.log`（Range 两页 1840P/0F）、`/tmp/k80c-idl1.log`（三页与刀80b 恒等）
- chain80 终判：`/tmp/s10k91-chain80.log`＋逐腿 `/tmp/s10k80-leg-{san,dom,tt,ref}.log`（bin 391912d0872e 全程零漂移）；F 名册对比件 `/tmp/k79-dom-f.roster` vs `/tmp/k80c-dom-f2.roster`
- 刀79 池基线订正：[刀79 证据](2026-11-29-s10k91-knife79-dom-idlharness-unlock.md) 文末订正段
