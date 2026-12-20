# 刀k244：custom-elements 反应域两修（ctor 窗口静默＋realm define 走查 conn 补位）

日期：2026-12-07　流：wptfyi-dom　前序：刀k243（cb0332e1a template contents owner 域三修）

## 挂账来源

k243 电池 wc armB F 池定位下轮刀位＝custom-elements 48F 散簇（census 92,677，DC-3 ≥94,093 缺口 1,416）。solo 复跑聚敛出 17F 三层：

1. **reaction-queue.html 6F**（T1 六日志序列、T2/T3 ctor 内自变异缺 conn 日志、T4 detached ctor append 不产 conn、T5 ctor 内变异他人元素、T6 adopt 前拉）。
2. **upgrading-enqueue-reactions.html 3F**（T1/T2/T3：write 建 iframe 元素 define 升级后缺 attributeChangedCallback/connectedCallback 日志）。
3. **enqueue-custom-element-callback-reactions-inside-another-callback.html 8F**（iframe realm 内直接构造管线全死，`got [] length 0`——非本刀射程，挂账）。

## 机制定谳链（k243 bin 6c033853 上两步 probe）

1. **probe1（write 流树形）**：`contentDocument.write` 造的 iframe 元素 parentNode 链断裂——`el.parentNode === contentDocument.body` false，链 `TEST-ELEMENT→BODY→null`（`_zwMBuildBodyTree` 产节点 append 到私有 `_tree` ensureTree body，非工厂 body；包装二元性：write 树 body 无父，动态 append 元素链 DIV>BODY>HTML>#document 完整）。⇒ `_elConnected` 对 write 流元素不可靠。
2. **probe2（升级时点）**：升级面属性派发在 ctor 执行期即触发（ctor 内 `setAttribute` 立刻回 acb）＝spec 应静默入队、升级完统一派发；conn 侧 `_ceUpgradeNode` 有 `_elConnected` 快照门但 realm define 走查 `_zwCeRealmDefineUpgradeWalk` 调 `_ceRunCtor` 裸调（无 conn 臂）＝write 流 define 后 conn 缺失根因。

## 规范依据（4.13.6 custom element reactions，fetched 本轮）

- **升级步骤序**：upgrade-an-element step 4 属性入队（从 attribute list enqueue，**enqueue 时点在 ctor 之前**）→ step 5 conn 入队（若 connected，**快照先于 ctor**）→ step 8 调 ctor → 升级完成统一 invoke reaction queue。
- **ctor 内静默**：元素处 precustomized 状态（upgrade 状态机 failed→precustomized→custom），precustomized 期间 attributeChangedCallback/connectedCallback 不派发；step 10 ctor throw 终态＝reaction queue 清空（丢弃所有已入队反应）。
- **define 候选域**：upgrade-particular-elements-within-a-document 候选＝document 的 shadow-including descendants ⇒ define 触发的升级候选**无条件已连接**（不逐元素判 connected）。

## 刀面（part03 +134/−6，域外不扩）

- **S1 ctor 窗口静默**：`_ceRPrecust` WeakSet＋`_ceRPrecustN` 计数（O(1) 快路径零 WeakSet 探测）＋`_ceRCtorThrew` 单槽标记。
  - `_ce_dispatchAttrChange` 顶部 `_ceK244AttrSilent` 门（precustomized 或未升级＝静默；throw 后未升级态也静默）。
  - `_ceApplyConn` acb3/ccb/dcb 三派发点 `_ceK244ConnSilent` 门。
  - `_ceRunCtorInner`：ctor 前 snapshot（observedAttributes 交集＋去重＋`{n,v,ns:null}`）→ 入 precustomized 集 → ctor → 出集；两 catch 臂标 `_ceRCtorThrew = el`；收尾 `if (_ceRCtorThrew !== el) _ceFireInitialAttrChanges(el, ctor, _k244Snap)`（**enqueue 时快照**＝ctor 内变异不影响初始 acb 参数；throw 跳过＝spec step 10 丢弃）。
  - `_ceFireInitialAttrChanges` 新增 snapshot 臂（迭代快照 acbS 逐条，无快照退 live 读）。
- **S2 realm define 走查 conn 补位**（`_zwCeRealmDefineUpgradeWalk` S2 臂，`_ceRunCtor` 之后）：`_ceRCtorThrew !== k` 门（ctor throw 不派 conn）＋`_ceConnKeyFor` 双键（handle＋plain）was 门防重＋恒真连接判定（**勿用 `_elConnected`：write 流树 parentNode 链断〔probe1 实证〕，spec define 候选＝document descendants 恒已连接**）＋ccb 存在则调。
- **升级 conn 快照**：`_ceUpgradeNode` 升级前 `_elConnected` 快照（spec step 5 enqueue 时点先于 ctor），conn 臂条件 `_k244UpCs && !_k36UWas`。
- spec 链接：custom element reactions（https://html.spec.whatwg.org/multipage/custom-elements.html#custom-element-reactions）＋upgrade-an-element／enqueue-a-custom-element-callback-reaction／invoke-custom-element-reactions 各算法定义点。

## 验证

### solo 目标页（k244 bin 9848b243）

| 页 | k243 face | k244 face | 判 |
|---|---|---|---|
| custom-element-reaction-queue.html | 0P/6F | **5P/1F** | ✅ +5（T1 六序列、T2/T3 conn 补齐、T4 单日志、T5 七日志全绿；T6 adopt 前拉挂账＝需完整 reaction stack） |
| upgrading-enqueue-reactions.html | 2P/3F | **4P/1F** | ✅ +2（conn-enqueue／acb-before-conn 两测翻绿；残红＝failed-to-upgrade throw 门测试，armA 同测同红＝既有） |

**+7F 翻绿候选**。

### solo 回归面（k244 bin vs k243 电池 armB 基线，逐页计数对账）

| 页 | k244 solo | k243 armB 基线 | 判 |
|---|---|---|---|
| reactions/（534 子测） | 534P/0F | —（无 F 面） | ✅ |
| attribute-changed-callback.html | 3F/10P | 3F/10P | ✅ 恒等 |
| connected-callbacks.html | 89P/0F | — | ✅ |
| disconnected-callbacks.html | 40P/0F | — | ✅ |
| microtasks-and-constructors.html | 1F/4P | 1F/4P | ✅ 恒等 |
| custom-elements/Document（ctor 面） | 5F/45P | 5F/45P | ✅ 恒等 |
| upgrading.html | 28P/0F | — | ✅ |
| document-write 面 | 1F/1P | 1F/1P | ✅ 恒等 |
| throw-on-dynamic/counter-construct | 22P/0F | 22P/0F | ✅ 恒等 |

**solo 回归 REG=0**。attribute-changed-callback 3F＝define snapshot 既有机制（非本刀域，挂账）。

### 电池 A/B（arm A＝/tmp/k243-bin `6c033853`＝cb0332e1a 基线；arm B＝/tmp/k244-bin `9848b243`＝k244 刀面）

- 编排＝`/tmp/k244-ab.sh`（md5 `0cea8645` 冻结）：双 bin md5 门禁＋探针页在树预检 ABORT＋test-guard 2400s 墙钟（--per-proc-mem 4 --total-mem 8），wc→dom 双语料四腿串行；setsid detached（launcher pid 1889397）＋done 标记 waiter（扛过 CC 会话重启，实测存活）。
- 四腿完跑 rc=1（F 面存在常态；墙钟 wc 8m15s/9m10s、dom 14m00s/11m05s，全部远低于 2400s 限）。
- **wc（363 页双臂恒等）**：armA 18,028P/196F/8T、armB 17,941P/189F/8T——F/T 页 diff 恰 2 页＝**本刀增益 +7P/−7F 零 P2F（与 solo 精确闭合）**：reaction-queue 0P/6F→5P/1F、upgrading-enqueue-reactions 2P/3F→4P/1F。gethtml.html P3484→P3390（−94）＝整页 Timeout 页预算截断浮动族（k242 同页 +107、k243 同页 −1148 同族，T 双臂恒 1）不计增益。
- **dom（388 页双臂恒等）**：armA 59,872P/3F/5T、armB 60,341P/3F/4T——F 页集双臂恒等（`events/Event-dispatch-on-disabled-elements`〔Real clicks on disabled elements〕＋`events/keypress-dispatch-crash`〔整页〕＋`idlharness.any.js`〔Document interface @@unscopables〕各 1F，verbatim 实测）REG=0；interface-objects.html T1→T0（P23 恒等、armB 页完跑）＝已知整页 Timeout wobble（solo 必不复现族）；ΔP +469＝Range-mutations 双页截断窗口浮动伪影（dataChange +194/replaceData +275，F/T 双臂恒 (0,1)）。
- 判读脚本按页路径键（`([^:]*?) :: ` 捕获组）对账——测试名键会把子测名误当页名（本轮判读器初版踩此坑后修正重跑）。
- **并发窗备注**：电池四腿与 s967 收账流同 clone 并发在飞；s967 的 `pull --rebase --autostash` 把本刀暂存翻回未暂存并快进 HEAD（cb0332e1a→28d07fab8，并入 wptfyi-html 刀k226 engine 刀面），刀体 hunks 域不相交零冲突；判读域双 bin 冻结于 /tmp，与树状态无关。

**增益 +7F 翻绿 → census 92,677 → 92,684，距 DC-3 ≥94,093 = 1,409**。

## 挂账

1. **reaction-queue T6 adopt 前拉**（1F）：七日志序 `[adopt1,adopt3,conn3,attr3,conn1,adopt2,conn2]` 需完整 spec 反应栈机制（per-element queue＋CEReactions 帧栈＋backup queue＋microtask 排空）——k245 候选刀位。
2. **enqueue-custom-element-callback-reactions-inside-another-callback.html 8F**：iframe realm 内直接构造（`new ParentElement`）反应管线全死（日志空集）——base 派发面＋队列语义两层，k245 候选。
3. **upgrading-enqueue-reactions 残红「failed to upgrade」**（1F，armA 同测同红＝既有非新引）：ctor throw 后 expect log.length==1 仍多派发——疑点＝S2 门 `_ceRCtorThrew !== k` 的 k（walk 面 proxy）与 `_ceRunCtorInner` catch 标记对象（node）可能分属 wrapper/node 两面使 throw 门失效，需 probe 定谳后修（proxy/node 身份二元性老域）。
4. **attribute-changed-callback 3F**：define snapshot 机制（observedAttributes 返回后 define 的入队时点）。
5. **held-strongly 4F**：GC/WeakRef 时敏面。
6. **microtasks-and-constructors 1F**：parser microtask 时点。

## 环境备注

- 判读 bin 构建：`systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=2G env RUSTY_V8_ARCHIVE=$HOME/work/v8-anchor/librusty_v8.a cargo build --release -p zero-wpt-runner`（v8 archive 实体在 `$HOME/work/v8-anchor/` 下）；shim 拼接 34 part `node --check` 过（10,962,172 字节）。
- numstat 以 `git diff --numstat` 实测（part03 +134/−6）。
- 探针页 zz-k244-probe1/2 跑后已删除（wpt-data gitignored 不入库）。
