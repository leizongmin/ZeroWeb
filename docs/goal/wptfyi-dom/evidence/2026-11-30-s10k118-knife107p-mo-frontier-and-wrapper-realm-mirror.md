# s10k118 · 刀107' MO 解析期前沿钳制双刀面＋刀107'v wrapper 回归返修（writer 席）

日期：2026-11-30（晚轮收口）。席位：k107-（writer 席）；核验席 k107v-（刀107'v 双刀并行已推送，见 [同日核验席证据](2026-11-30-s10k118-knife107v-cross-realm-cluster.md)）。

## 提交

| 刀 | commit | 面 |
|---|---|---|
| 刀107'v 返修（wrapper realm 归属双路镜像） | `2084ef188`（rebase 前本地号 `d173095dd`） | part01 names206 包装点 +13／part05 defer 通道包装点 +10 |
| 刀107'（MO 解析期前沿钳制） | `f7349bc9d`（rebase 前本地号 `2f6a61e07`） | part01 +383/−75（9082-10202 区）／part06 +50 |

提交拆分：part01 双刀共域，按 hunk 区选择性暂存（`git diff` 导出→hunk 过滤→`git apply --cached`；提交① staged blob 经 32 件拼接 `node --check`＋`_k107*` 标记零残留双验）。tip 树拼接 md5 `f6820970aa53b97b433caebd9ba379fa` 与 arm B 源码拼接恒等（判读域字节闭合；rebase 落 k187 .rs 域后复验仍恒等）。

## 刀107' MO 两案根因双面

靶：`dom/nodes/MutationObserver-document.html` 两子测（parser script insertion mutation／removal of parent during parsing）。

1. **part01 `_moClampRecordToParseFrontier` 缺 detach 链分支**（9461-9486 区，消费点 9712）：解析期 MO record 前沿钳制中，前沿（执行中脚本）位于本 record removedNodes 子树内时，旧判据只按「前沿链未达容器」放行——祖先链整体摘除场景（removal of parent during parsing）判不了嵌套 script 的移除态。
2. **part06 setter 尾缺边界补回放**（12989-12994 区）：规范微任务 checkpoint（「插入下一 script 后、执行它前」投递记录）未模拟；`_moReplayFrontierAdvance` 同步投递补齐该边界。

**位移补偿**（12938-12967 区）：首版自建台账 `_zwRemovedSels` 终局证伪——part03 `_zwMarkRemoved` 只标顶层移除节点，嵌套 script 随祖先链摘除不标，台账直查漏计。终形复用 s365 `__zwParseScriptSelMap`（宿主页面脚本阶段起点构建的 sel→文档序表，webview.rs:5252-5257 投递）：setter 按 `_zwCurrentScriptIdx` 反查 sel→活 script 列表按自身 sel 定位——对移除短少与动态插入位移双免疫；无表时保守回落执行期 DOM 一致假设（已知限制注记 part06:534）。

## 刀107'v 回归根因与返修（probe 定谳链在案）

刀107'v 导出函数烙章包装（`fn.apply` 转发＋调用期窗章）换函数身份后，realm 归属**两路**消费方都断链：

1. part03 R187 派发循环按 fn **属性**读 `_zwRealmWin`（20526 区；对象 listener 同路）；
2. part05 `EventTarget.prototype.dispatchEvent` 独立循环对**函数** listener 只走 `__zwRealmOf` Map **身份**反查（21230-21232；21227 属性读仅 object——旧码一直由 Map 补位）。

wrapper 后 Map miss → `report(err, null)` → 主窗 fallback（part03:20335-20381 `_dispatchToListeners` 直调不设 target）→ Event-dispatch-throwing-multiple-globals 案1 `errorEvent.target === w` 实得 null。首版只镜像属性印记（probe brandIsW=true）仍红——DIAG 定谳 party 派发不走 part03 循环（无 CATCH 行）→ part05 独立循环读法核实 → 补 Map 镜像后翻绿。返修＝两 wrapper 工厂双路镜像（`_zwRealmWin` 透传 undefined 不覆盖＋`__zwRealmOf.set(wrapped, get(fn))` has 才登记）。

## 双臂 A/B 电池判读（B−A Δ）

**判读域漂移教训**：首跑单臂电池 22:47 发射（bin 24979615），窗内 22:56-22:58 兄弟席 pull --rebase 落刀107'v/刀108'v/Origin/k186——发射域≠树终态，单臂对 k106 旧基线的 comm 只作定位，定谳改双臂对现 HEAD（沉淀 [patterns learning](../../../learnings/patterns/2026-11/2026-11-30-battery-judge-domain-drift-dual-arm-ab.md)）。

| 臂 | bin md5 | 内容 | 副本 |
|---|---|---|---|
| A | `62475bb5a643dc5d4ca378777d4f5553` | 纯 HEAD（91ac3359a） | /tmp/k107-armA.bin |
| B | `3b1ab5b96d820dab9971af40f1dab7f6` | HEAD＋返修＋MO 刀 | /tmp/k107-armB.bin |

串行发射（k107A 15:20Z→k107B 15:56Z），发射器 /tmp/k107-ab-battery.sh 内嵌 md5 断言，五腿 test-guard 包裹（--per-proc-mem 4 --total-mem 8；ref 1200s）：

- **dom**：A 9F/60141P → B 6F/60202P；F 集 diff 恰删 3 行（MutationObserver-document ×2＋Event-dispatch-throwing-multiple-globals 函数 listener 臂）零新增红；Timeout 集恒等（Range-mutations ×2＋cross-origin-named-access 已知）
- **solo**：byte-identical（diff 空）
- **tt**：15F 恒等；**san**：5F 恒等
- **reftest**：双臂 Layout 521/521＋Text 204/204
- B 臂靶面：MO-document 4/4＋Event-dispatch 2/2

P Δ +61＝+3 真实（三翻转）＋58 截断噪声（页预算截断落位浮动，F 集权威）。

**HEAD 复验（rebase 后自动闭合）**：rebase 落上游 css 刀k187 `.rs` 域（js_dom_bridge/style-system，与 shim 零相交），HEAD 重建 bin `439078a6739389c5052e2e2fd4923ed4`（BUILD 1m04s rc=0），双靶页 solo 复验 MutationObserver-document 4/4＋Event-dispatch-throwing-multiple-globals 2/2 恒等（/tmp/k107-rv-{mo,ed}.log）。

## 双席协调

兄弟席注记「合并树五腿电池待 writer 席收口后发射、核验席不抢先」——本席收口兑现（其判读 bin 03a992cb 即合并树预演，MO-document 4/4 已预证）。part01 双席 hunk 域不相交（兄弟 3670-3980／本席 9082-10202），双刀字节共存工作树由本席一并收口提交。/tmp 工件：writer k107-*／核验 k107v-* 分域；判读回执 /tmp/k107-battery-verdict.md（v2，根因订正＋漂移教训）。

## 残面

- dom 散单五页 1F each（EventListenerOptions-capture 已被刀108'v 收）：Document-URL「with redirect」／remove-and-adopt-thcrash／keypress-dispatch-crash／click-on-absolute-pseudo／no-focus-events-at-clicking「Click editable link」
- idlharness.any unscopables 1F 已定谳接受；上游 TT 1 行跨流挂账不变
- DC-3 census 87,646 距验收线 ≥94,093 余 6,447（本轮增益未入快照口径，方向增益 +3）
