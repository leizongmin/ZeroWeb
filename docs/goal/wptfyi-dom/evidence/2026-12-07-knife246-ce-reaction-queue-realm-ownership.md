# 刀k246：CE 反应队列（per-element queue + op 边界排空）＋ iframe realm 直构归属＋本地树 attr 派发

日期：2026-12-07　流：wptfyi-dom　前序：刀k245（c1fcb6287 CE ctor 抛错原型回滚按面收窄）

## 挂账来源

k245 收账挂账①②：reaction-queue.html T6（adopt 前拉 1F，完整 spec 反应栈）＋ enqueue-custom-element-callback-reactions-inside-another-callback.html 8F（iframe realm 内直接构造 `new ParentElement()` 反应管线全死，`got [] length 0`——base 派发面＋队列语义两层）。

## 机制定谳链（probe 三步，k246 双臂 bin 上）

1. **Gap 1（所有权）**：zz-k246-probe2 身份取证——`new ParentElement()`（定义在 iframe per-realm registry）产物 `ownerIsIframeDoc=false ownerIsMainDoc=true`：HTMLElement ctor WC-M1 直构臂硬编 `globalThis.document.createElement` 使元素落**主文档** handle；挂回 iframe 树后 k117f 按 node document（主文档）反查定义恒 miss → 连接/属性反应全死（probe1 C/D FAIL、目标页 8F `got []`）。
2. **Gap 2（队列语义）**：引擎生命周期回调同步内联派发，spec 反应栈语义（mutation op 入队 → op 尾逐元素排空；嵌套 op 尾先排空受累元素队列；#760 回调存在性检查先于调度）两条钉面失效——T1 嵌套 remove 的 [connected,disconnected] 前拉、T6 setAttribute 嵌套 flush（`adopted el1→adopted el3→connected el3→attr el3→connected el1→…`）。
3. **Gap 3（本地树 attr 死）**：probe3 函数源取证——iframe/impl doc createElement 产物是 `_zwIframeCreateElement` 本地树元素（part05），其 setAttribute/removeAttribute 是纯属性数组写器零 CE 钩：`new ChildElement` 后顶层 setAttribute `afterTopSet=[]`（attr 恒死，drain 语境无关）；连接侧走 _ceApplyConn plain 走查而变更侧无派发站。
4. **Gap 4（T6 判据体读面）**：probe5 逐层计数（入队 7/任务 7/异常 0/log 6）＋ helper 源考古——`create_attribute_changed_callback_log` 调 `element.getAttributeNS(namespace, name)`，本地工厂缺此方法 → attr 回调体内 TypeError（被反应队列 job 内层 catch 吞）→ 日志条目静默丢失。

## 刀面（part03 +133/−7、part05 +82/−0、part06 +53/−0）

- **反应队列**（part03）：`_ceRQQueues`（connKey → {node, jobs}）＋ `_ceRQScheds`（op 调度栈）＋ `_ceRQEnqueue`/`_ceRQDrainList`（末位补扫防 dedup 复用早位丢派发）。_ceApplyConn＝变异 op：push 调度列表 → walk 三站（adopted/connected/disconnected）改入队（#760 前提门/k244 ctor 窗静默门原位）→ 函数尾按调度序排空 → pop（walk 域内唯一 return 在 push 前，排空不可跳过）；`_ce_dispatchAttrChange` cb.call 改完整嵌套 op 形（push→入队→排空→pop，T6 实证 enqueue-into-top 形顺序错）。
- **realm 直构归属**（part03）：`_zwMakeCERegistry` 登记表→实例反查 `_zwCeRealmInstByTbl`＋`childInstance.__zwCeRealmDoc`（part05 传 doc）；`_zwCeFindDefByCtor` 回传 `reg`；WC-M1 臂按 `reg.__zwCeRealmDoc || globalThis.document` 定 createElement 归属（主表命中 reg=null 行为不变）。
- **attr 派发补站**：`_ceEntryFor` per-realm 回落臂（k117f 同门＋k30 同款页级快径，非 realm 页零新增成本）；`_zwIframeCreateElement` setAttribute/removeAttribute 补 CE 变更步派发（主表＋is 通道＋node document 默认 registry 三级反查）＋getAttributeNS 读面。
- **adopt reaction**（part06）：`document.adoptNode` 真分支补 adopted reaction 入队 op（spec concept-node-adopt；定义按**摘除/重章前**旧 node document 反查——k117f per-realm 面；跨文档判定＝旧 ownerDocument ≠ 本文档；T5 嵌套排空先拉 pending connected 再 adopted）。
- **不变面**：升级/define 走查面派发（19231 等）保持同步（k244/k245 语义）；form-associated notify 站点保持原位（调度序经 per-element queue + sched 序自动保持 ccb→attr(FACE) 相对序——triage 双臂恒等实证）。

## 验证

### solo 目标域（armB `64c822f2`）

| 页 | armA | armB | 判 |
|---|---|---|---|
| enqueue-custom-element-callback-reactions-inside-another-callback.html | 0P/8F | **8P/0F** | ✅ +8F 全绿（T1-T8 全序对） |
| custom-element-reaction-queue.html | 5P/1F | **6P/0F** | ✅ +1F（挂账①销案） |
| upgrading/upgrading-enqueue-reactions.html | 5P/0F | **5P/0F** | ✅ k245 增益保持 |
| parser/parser-fallsback-to-unknown-element.html | 4P/0F | **4P/0F** | ✅ 恒等 |
| zz-k246-probe1（判定后已删） | 3P/4F | **7P/0F** | ✅ C/D（直构时序/T1 复刻序）翻转 |
| probe2/probe3/probe4/probe5（判定后已删） | — | — | ✅ 归属/时序/嵌套序/逐层计数取证完毕 |

FACE/reactions triage 双臂恒等：ElementInternals-setFormValue 55/0、ElementInternals-form 2/0、ElementInternals-labels 3/0、reactions/DOMStringMap 8/0、DOMTokenList 19/0、CSSStyleDeclaration 30/0、Attr 2/0（A=B 逐页）。

### 电池 A/B（`/tmp/k246-ab.sh` 四腿串行 guard 包裹 11:41→12:20Z 完跑全 rc=1＝语料尾常态）

- **wc 363 页集双臂恒等**：armA 18206P/188F/8T → armB 18135P/180F/8T。F/T diff 恰 3 页：
  - 目标两页增益精确闭合零 P2F：custom-element-reaction-queue P5/F1→P6/F0（+1，挂账①销案）、enqueue-…-inside-another-callback P0/F8→P8/F0（+8，挂账②销案）＝净 +9；
  - **1 REG：reactions/Document.html P12/F0→P11/F1**（T3「adoptNode on Document must enqueue an adopted reaction…」`assert_array_equals lengths differ, expected ["adopted"] length 1, got ["adopted","adopted"] length 2`）。
  - P 浮动族：gethtml −79（双臂 T1 恒等；k242 +107/k243 −1148/k244 −94/k245 −220 同页同族截断噪声）；全绿页 P 零移动（逐页对账核实）。
- **dom 388 页集双臂恒等**：armA 60344P/3F/4T → armB 60308P/3F/4T，**F/T 页集恒等（3F/4T）F 多重集 SAME＝REG=0**；P 浮动族 Range-mutations dataChange +17 / replaceData −53（双臂 T1 恒等，±150 已知抖动带内）。
- 判读双源采信：写者席 `/tmp/k246-judge.py` 与核验席独立预判读（K246-VER-NOTICE-adopted2-reg.txt，wc 腿完跑即判早于电池收尾）数字逐项一致。

### REG 定谳与返工（同日小刀，哨协议 part03 +8/−1、part06 +6/−1）

- **机制链**（核验席 solo 双臂复现＋源码考古闭合）：k212 委托 face（part03 detached/查询域文档字面量 adoptNode）先以 `_ceApplyConn(node, true, tgt, adoptOnly)` **预派发** adopted（args 正确：old=源 iframe doc、new=接收者 newDoc）再转发主 face `globalThis.document.adoptNode(node)`（裸调丢 this）；k246 新增 R2818 adopted 臂（门 oldDoc≠主文档，本形命中）**二次入队**（args 错：new 硬传 `globalThis.document`）；两臂各自 op 内排空，队列 dedup 跨 op 无视野不收敛 → 双 adopted。armA 单派发（仅 k212 预派发）故 T3 过。
- **返工**：转发窗口全局哨 `_zwAdoptDelegateGate`——part03 k212 预派发前置位＋`try/finally` 复位（防 R2818 抛 Document 节点错残留哨抑制后续直调），part06 hook 门读哨抑制。存活的单派发＝k212 预派发臂（args 正确，k246 臂 args 错形随抑制一并消除）；直调面（reaction-queue T5/T6 主文档/iframe 直调 adoptNode）不设哨零扰动。核验席处方为 per-node 章（`__zwK246AdoptHandled`），本实现取全局哨同策略——重入边界（回调内再 adoptNode 于哨窗内）行为＝armA 形（hook 本不存在），保守面收窄。
- **armC 复验**（哨修复面 bin `a2c0952f`＝12:17Z 编译产物，双端哨字节 grep 4 命中含写端 1；b2 `12:12Z` 为哨落盘前中间重建 0 命中弃用）：solo Document.html 12P/0F 回绿＋两目标页 8P/0F、6P/0F 增益保持＋adopted-callback 71P/0F、connected-callbacks 89P/0F（k212 面零扰动）；wc 腿电池复验见下。
- **armC wc 腿电池复验**（`/tmp/k246c-bin` 单腿 12:21→12:30Z rc=1；腿扫入核验席遗留 dump 探针 zz-k246-reg1.html＝364 页，探针设计恒 F 已剔除并清理，剔除后 363 页）：**armC 18177P/179F/8T**。判读：Document.html P11/F1→**P12/F0＝REG 闭合**；两目标页 6P/0F、8P/0F 增益保持；**对 armA 全域 F/T diff 恰剩两目标增益页＝零 REG 收口**；P 浮动 gethtml +41（armA→armB −79 / armB→armC +41 振荡带内，双臂 T1 恒等）。
- **dom 免重跑论证**：dom armB F/T 页集双臂恒等＝k212 委托双派发形在 dom 语料未显形；armC 仅抑制该形（直调面零变化），不可能新造 F。下轮电池即含哨面全覆盖。


## 探路教训（判定后归档）

1. **attr op 必须完整嵌套形**：enqueue-into-top 形把 ac(el3) 压到外层 op 尾、el1 后续 connected 先跑（T6 trace 证伪）；完整 push→入队→排空→pop 在顶层/嵌套期同形成立。
2. **计数 probe 双臂读位陷阱**：probe5 的 `pre/post` 两表达式同在 appendChild 后求值＝pre 恒等于 post——前置捕获必须独立语句（本轮以 ENQSEQ/TAIL 序列代替 pre/post 对）。
3. **job 内层 catch 吞判据体 TypeError**：`create_attribute_changed_callback_log` 的 getAttributeNS 缺失走 job 内层 `catch(_e){}` 静默——job 级异常计数探不到，须 helper 源考古闭合（Gap 4）。
4. **WPT 测试名方向再验证**：T5 grep 首中是 WITHOUT-adoptingCallback 变体（断言体与名反向），真 WITH 变体在上方 30 行——方向归因前 cat 判据体（教训在案再证）。
5. **跨 part 哨协议单端落地静默失效**：委托去重哨初版只落 part06 读端、part03 写端缺失＝哨恒假静默失效（solo 仍红才暴露）；跨 part 协议两端必须同刀同验（本轮中间产物 b2 bin 0 命中即此形，字节 grep 双端命中才冻结）。
6. **电池 bin 冻结后禁再触刀面**：哨修复在电池发射后落盘＝判读 bin（armB）不含修复、工作树/提交面超前于判读域——REG 由电池判读域暴露属预期，但收账必须按「判读域 bin＋返工 armC 复验」双段记账，不得把未判读字节记成已验证。
7. **solo triage 名单须含定义域全亲戚面**：本轮 triage 列了 FACE/reactions 兄弟页但漏 reactions/Document.html（k212 委托 face 恰在此）——改动 adopt 派发面时，凡走 k212 detached/查询域 adoptNode 的语料页都在爆面上。

## 电池 REG 定谳与返工（T3 双派发）

电池 wc 腿暴露 1 新红：`reactions/Document.html` T3 `adoptNode on Document must enqueue an adopted reaction when importing a custom element`（A P12/F0 → B P11/F1，assert 全文 `got ["adopted","adopted"] length 2`）。**根因＝刀面设计断层**：part06 R2818 hook 门引用全局哨 `globalThis._zwAdoptDelegateGate` 抑制 k212 委托转发形的二次派发，但 part03 侧置位面从未落地（armB bin 字节取证：哨串 0 处）——test_with_window 语境 `contentDocument`（iframe doc）≠ 宿主 `globalThis.document`，k212 预派发臂正确派发 `(oldDoc=contentDocument, newDoc=impl doc)` 后转发 R2818，hook 快照旧 ownerDocument ≠ 宿主文档判为跨文档 → 第二条派发且 newDocument 错标宿主。T5 直调面无转发不受影响（solo 全绿与电池不矛盾——该路径仅 k212 委托形显形）。返工＝哨协议补全：k212 臂转发开始置 `globalThis._zwAdoptDelegateGate = true`（预派发内部异常保持置位——转发形 armA 本就零同步派发），R2818 调用 try/finally 复位（adopt a Document 抛错不残留哨）；直调面/`_k212Tgt` null 路径零扰动。

**字节链**（判读绑定）：armC `/tmp/k246c-bin` md5 `a2c0952f`（含置位串 `_zwAdoptDelegateGate = true` 1 处＋哨串共 4 处；armA/armB 哨串 0 处）。armC solo 七页全绿：Document.html **12P/0F**（T3 修复）＋inside-another-callback 8P/0F＋reaction-queue 6P/0F（目标恒等）＋upgrading-enqueue-reactions 5P/0F＋parser-fallsback 4P/0F（k245 增益保持）＋adopted-callback 71P/0F＋connected-callbacks 89P/0F（k212 面零扰动）。dom 腿免重跑依据：armB dom 判读 REG=0（388 页集恒等＋F/T 页集双臂恒等 3F/4T＋F 多重集 SAME）——k212 委托形若在 dom 语料显形，armB 对 armA 的 F/T diff 必显形而未显形，armC 哨修复对 dom 语料零可观测面。

**armC wc 腿电池复验**（12:22→12:30:51Z guard 包裹）：18177P/180F/8T。B vs C 唯一 F/T diff＝Document.html P11/F1→P12/F0（REG 精确闭合）；A vs C 唯一 F/T diff＝两目标增益页（reaction-queue +1、inside-another +8），F 页多重集 94→92 仅两目标键离池零新面；P delta 净 −29＝增益 +9＋gethtml −38（三值 3654/3575/3616 截断族带内，双臂 T1 恒等）。页集 364 含误入 REG 探针页 zz-k246-reg1.html（探针发射前未删＝协议违例，1F 为探针 dump 自身），判定后已删归还 363，判读剔除探针行。census 官方口径 **+9 → 92,694，距 DC-3 ≥94,093 = 1,399**。

**归因注记（编辑来源存疑，字节与语义已全量验证）**：part06 哨门（读端 +7 行）mtime 12:13:34Z，本会话无 part06 Edit 调用记录；同期本会话唯一并行写面为 part03 v1 置位（+1,036 字节，与 12:12 concat 增量吻合）。当时活跃执行体唯一（rally pid 885 + claude pid 523，无第二实例）。写入内容与 part03 置位端协议配对正确、语法过、solo/wc 补判全绿——收账前对 staged diff 全读把关，不因来源存疑放行未审字节。教训：**刀面跨 part 协议（哨/旗标）落地时必须双向核对读写两端**——只写读端门不写写端置位＝静默失效，且失效形恰是「solo 全绿电池显形」（solo 判读面未覆盖 k212 委托路径）。

## 环境备注

- 双臂 bin 均本轮构建、冻结于 /tmp（armA＝d1b6fd406 clean HEAD——本流 pull 并入 R5605 paint 改动后 pre-knife face 重冻结，A/B delta＝纯刀面；armB＝k246 face）。shim 拼接 34 part `node --check` 过（12,757,623 字节）。
- 判读 bin 构建式：`systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=2G env RUSTY_V8_ARCHIVE=$HOME/work/v8-anchor/librusty_v8.a cargo build --release -p zero-wpt-runner`。
