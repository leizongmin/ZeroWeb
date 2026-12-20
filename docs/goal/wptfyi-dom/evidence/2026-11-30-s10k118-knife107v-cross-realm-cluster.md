# s10k118 · 刀107'v cross-realm 簇双刀（核验席）：eval 递归＋TreeWalker 创建窗章

日期：2026-11-30（晚轮）。席位：k107v-（核验席/本席）；writer 席 k107-（part01 MO 钳制刀，并行在飞，hunk 域不相交）。

## 双刀概览

| 刀 | commit | 靶 | 根因 |
|---|---|---|---|
| eval 递归清除 | `568178632` | dom/events/Event-timestamp-cross-realm-getter | 刀㉙返修形包装体注释前提与 ES 作用域序相反（with 对象环境记录建在函数环境内侧，块内裸 `eval` 先解析 win own eval＝包装体自身 → 无限自调用） |
| TreeWalker 创建窗章 | `e4b08bb60` | dom/traversal/TreeWalker-acceptNode-filter-cross-realm-null-browsing-context | 上游遍历器关联创建时 incumbent realm，iframe 移除（browsing context 弃）后走查应抛 InvalidStateError；单 realm 引擎无 realm 判，遍历器不知创建窗 |

## eval 刀（568178632）

- 病面：`cw.eval(任意体)` 无限递归栈溢出。zz-k107v-evt-probe2 实证最小字面量体即炸（`'"just a string"'` → `Maximum call stack size exceeded`），与求值内容无关。
- 修：part05 ~7019 区 `win.eval = globalThis.__zwNativeEval;`（own 槽直持原生 eval）。with(win) 内裸 `eval` 解析到 %eval% 本体＝真直接 eval、声明经 with 链落 win（原设计意图不变）、SHIMW 绕行不变；外部 `cw.eval(...)`＝间接 eval（单 realm 近似边界）。规范锚：sec-newfunctionenvironment / sec-object-environment-records / tc39 performeval。
- 验证：corpus 页 solo 翻绿；EventListener-handleEvent-cross-realm 5/5 零回归；corpus 消费面仅此一页用 contentWindow.eval（grep 全 corpus 实证）。

## TreeWalker 刀（e4b08bb60）

设计三段（part05 章＋part06 消费＋part01 真通道补窗）：

1. **同步执行窗章**：part05 `_zwCurExecFrameWin` 模块章；runInlineScripts（defer 通道）置位/finally 复位；part01 `_zwRunIframeScripts`（R206 合并 Function 真执行通道）s382 槽窗旁同形章（保存/恢复 prev，嵌套安全）。
2. **导出函数烙章包装**（补 onload 时序关键面）：corpus 的 iterator 创建发生在父窗 onload（R288 microtask），不在 iframe 脚本体内——同步章已复位。上游 incumbent＝「当前运行代码的 realm」＝helper（iframe realm 创建的导出函数）被调用时的 realm。单 realm 近似＝对 exportSuffix 导出的函数逐个包装（`fn.apply` 转发＋调用期 `_zwCurExecFrameWin=fw`、finally 恢复 prev、`__zwFrameStamped` 防双包）；part01 用 names206 面、part05 defer 通道用 functionNames 面。body onload 处理器调用（part01:3960 区在包装后取 `win[handlerName]`）同落 iframe 章。
3. **walker 侧消费**：part06 `_makeNodeWalker` 烙 `walker.__zwCreationFrameWin`（defineProperty non-enumerable，不污染接口枚举面）＋`_zwCreationFrameDead()`（主文档 iframe 扫描 `contentWindow === 章`，与刀56 R115 弃判同面；异常保守返活；无章保守零钳制）。nextNode/previousNode **先于 orderInit()** 抛 InvalidStateError——惰性物化会调 filter，corpus 第二断言 dummyFilterCalled=false 不容提前触。

### 通道定谳（probe stamped=false 追因，判读陷阱在案）

首版只落 part05 defer 通道——probe 页 `stamped=false`。追因：iframe 内联脚本真执行通道是 **part01 R206 合并 Function 形**（`_zwRunIframeScripts`，exportSuffix 落 win）；part05 runInlineScripts 是 defer 通道，`win._zwScriptsRan` 早退**不执行脚本**（R3254-E2 editing corpus 历史走 defer 通道故保留其章+包装）。两通道共享 `_zwScriptsRan` 门，防双包标记兜底。

### 验证（bin `03a992cb031620febcc479feeb363084`，合并树含 writer 席 MO 钳制 v3）

- 探针页 zz-k107v-tw-probe 五断言全绿（helperType/stamped/sameWin/frames 扫描/threw+InvalidStateError）——判读后已删。
- corpus 页 solo 翻绿（errorWasThrown=true＋dummyFilterCalled=false 双断言）。
- 邻域回归：traversal 全簇 **1606P/0F**；EventListener-handleEvent-cross-realm 5/5；Event-timestamp 1/1；MutationObserver-document 4/4（writer 席 v3 同批判读翻绿）。
- 已知近似边界：包装使导出函数 identity/arity/toString 面漂移（battery 宽面覆盖；ranges/ 簇回归在跑）；shadow-DOM 内嵌 iframe 的弃判扫描不达（corpus 无钉，保守不扩）。

## 双席协调

- writer 席 part01 MO 区（9082-10202）与核验席 part01 刀区（3903-3975）hunk 域不相交；双方字节共存工作树，各自选择性暂存（git diff hunk 过滤＋git apply --cached）。
- 合并树电池（两刀同批判读）待 writer 席收口后发射；发射器沿用 k106-battery 形＋发射时 md5 断言。
- /tmp 工件：k107v-（核验席）/ k107-（writer 席）分域；核验笔记 /tmp/k107v-verifier-removal-diagnosis.md 全程同步。

## 残面

- dom 余散单六页（solo 1F each，合并树 bin 03a992cb 现势）：EventListenerOptions-capture「Supports capture option」、Document-URL「with redirect」、remove-and-adopt-thcrash、keypress-dispatch-crash、click-on-absolute-pseudo、no-focus-events-at-clicking「Click editable link」；idlharness.any unscopables 1F 已定谳接受。
- 上游 TT 1 行跨流挂账不变；DC-3 census 87,646 距验收线 ≥94,093 余 6,447（本轮两刀增益未入快照口径，方向增益）。
