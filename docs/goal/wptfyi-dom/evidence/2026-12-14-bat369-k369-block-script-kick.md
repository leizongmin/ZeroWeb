# bat369 / 刀k369：stream 外链阻塞脚本 kick 链路 ＋ template content MutationObserver

日期：2026-12-14　分支：main　NEW bin md5 `892edfc44bb3ed3dac0f1ca623101cd1`

## 目标

- `stream-html-parser-blocking-script.html` 21F 收口（bat368-fixverify 基线）
- `stream-html-pending-text.html` 3F 收口

## 定谳：外链 kick 三根因（probe 三角测量）

probe 夹具：`zz-bat369-probe3.html`（A 页级控制 / B 流 kick / C 直呼门）与
`zz-bat369-probe4.html`（D live 容器 / E attached-on-demand），外链脚本
`resources/zz-mark369.js`（`window.events.push('mark')`）。shim 临时 trace 点
`globalThis.__zwK369T` 12 处，证据后全部拆除（刀体零 trace，已核）。

probe 判读（trace 序）：

1. **根因一：s118/R368 already-started 章**。`_p15Stamp`（part15）给解析产物
   SCRIPT 盖 `__zwFragNoExec`，物化入位时 R368（part04）把章转移进
   `_zwRanScripts[handle]` run-once 表。k369 kick 直用已落位原体呼
   `_zwPrepareSrcScript`，撞 already-started 身份门同步 bail——trace
   `kick -> gate-async=false -> cb` 无 fetch，全流脚本假红。
   修：kick 前摘章 `delete liveRun.__zwFragNoExec` ＋ 清
   `_zwRanScripts[handle]` 转移标记（fetch 发起臂重置 run-once，成功 kick
   后 later-move already-started 语义由重置恢复）。
2. **根因二：s355 交付排水门死锁**。交付窗内（`__zwDeliveryDrainActive`，
   webview.rs 交付循环置位）promise_test 起流 kick，`_zwDrainHold355` 把
   arm96 挂进 `__zwDrainPendingSrcArms`，交付毕 flush 只针对写流臂——流
   kick 挂起永不执行——trace `kick -> hold355 -> gate-async=true`。
   修：`_zwDrainHold355` 加豁免分支 `__zwP15StreamBlockedCount > 0 → false`
   （流 kick 与写流同 s353 语义：src 先于其后 markup，hold 会死锁该序）。
   计数由 part15 kick 置位、cb 收口递减（sync bail/取回链尾/abort 各路径
   cb 均经此）。
3. **根因三（假 stall）：页面生命周期窗**。豁免后 trace 停在
   `resp:200:ok=true -> text-ret`，`chain-then`/`chain-catch` 不触发、cb 不
   调——初判 fetch 链 stall。多探 poller（250–1650ms ×5）证明链路本身
   **全通**：probe 页加 2000ms 等待后完整链
   `kick -> arm96 -> resp:200 -> text-ret -> chain-then -> exec -> cb ->
   poll0..4 fulfilled`，外链事件真实入 events。前态 stall 之真相＝probe 页
   无等待时 harness 判页完成后引擎停泵，`_r.text()` settle 的反应
   microtask 无机会跑。**非 shim 缺陷**——真实测试页自带等待窗，无此问题。
   （此前 side-observer 见过 `text-done`，与此一致。）

## 刀体（6 文件，+412/−28）

- `part01.js`（+13）：F1 template content 视图 observe 分支——视图是 plain
  对象（无 handle/sel，nodeType 11 不在 R189 门），惰性合成键
  `__zwTplMoKey`、注册键 `'h:'+key` 与 part04 发射点对齐。
- `part04.js`（+44）：F1 视图三 mutator（appendChild/insertBefore/
  removeChild）`_mo_deliverToId` 直投 childList（同闭包可直呼）。
- `part15-positional.js`（+310/−25）：F1 合并臂＋ap-op 臂 characterData
  经 `globalThis.__zw_mo_notify_text_parent` 桥补投（part15 在主 IIFE 外，
  不可直呼 `_mo_deliverToId`）；外链 kick 臂（src 非空非 defer 走
  `_zwPrepareSrcScript` 直呼已落位原体；defer 入队；内联走
  `_p15EvalScripts`）；摘章＋run-once 清；blocked 计数置位/收口。
- `part03.js`（+31）：`_zwExecFetchedImpl` 头 gate 判（gate.off/脱树 → 跳
  执行与 load 只回 cb）；求值窗 `__zwP15IgnoreDestructive` 计数（外链流
  脚本体内 document.write 忽略，part06 入口读，finally 幂等清）；
  `_zwDrainHold355` k369 豁免分支。
- `part06.js`（+6）：write 入口读 `__zwP15IgnoreDestructive` 计数静默忽略。
- `testharness_py_routes/mod.rs`（+11/−5）：.sub.js/.sub.html 臂按请求查询
  串 `{{GET[name]}}` 替换（先例＝.html fetch 通道）——slow.sub.js 事件域
  模板字面残留使事件恒空。

## 判读

### pending-text：3F → 0F（全收口）

solo（/tmp/k369-pt-clean.log，NEW bin）：26 Pass / 0 Fail。基线三 F 全转绿：

- template.streamHTML coalesces inside template.content（F1）
- streamHTMLUnsafe({runScripts}) flushes pending text before blocking
  script（kick 链路）
- Resumed fragment parser after self-removing external script（kick 链路
  cb 恢复续流＋self-remove 案邻接合并）

### blocking-script：21F → 12F ＋ 页级 Timeout（净收口 8）

solo（/tmp/k369-bs-clean.log，NEW bin）：14 Pass / 12 Fail / 1 页级
Timeout（pending=4）。基线 21F 中 9 个转绿，残余 12F 全部在基线 21F 清单
内＝零回归。

新形态：基线页 30 子测全部 settle 无页级 Timeout；NEW 页
streamAppend/Prepend/Before close-waits 4 子测挂起（无结果行）→ 页级
Timeout。机理（判据体核对）：变体判据在 close 启动后
`promise_rejects_js(t, TypeError, writer.write(...))` 等待 write reject；
页面 `slow.sub.js?pipe=trickle(d0.5)` 的 trickle pipe runner 不支持、
500ms 窗时序坍缩，close 与 write 交错窗内 write-after-closed 的 settle
行为与期望（reject）不符时 promise 挂起。第一跑同批子测 Pass（500ms 窗
判定未触发跳过窗口断言）、第二跑挂起＝跑间抖动，非确定回归。

### dp 全腿电池（NEW bin 892edfc4 对 BASE＝bat368-fixverify HEAD log）

NEW 3214P/242F/4T vs BASE 3200P/228F/6T（双侧滤 zz-* probe 页域；BASE log
含 bat368 时代 zz 探针页 17 F 行已剔）。行账闭合：F 211→242＝−14 转绿＋45
新暴露；P2F＝0（comm 多重集零回归实锤）。

- **转绿 14F 行**：blocking-script 9F＋pending-text 3F＋stylesheet-does-
  not-block 2F；另 F2P 同页 newP 5 行（blocking-script）等 ΔP 面。
- **页级 Timeout 解锁 3 页**：stream-html-reentrancy（17F+1T→36F 全结果）、
  html-unsafe-external-scripts-async（1T→12F 全结果）、unsafe-and-trusted-
  types-external-scripts-async（1T→11F 全结果）——此前外链 kick 卡死整页
  （流 blocked 挂死泵），kick 链路修复后页跑到深层子测。45 个新 F 全部为
  基线挂死期间从未产生结果行的子测（async/defer/tt 交互、foster-parented
  CE abort 面）＝**解锁暴露面，非回归**（fyi 计分口径：挂死页掩蔽的深层
  F 原不可见）。
- **defer-async-script**：页级 T→子测级 T（`element.streamHTMLUnsafe:
  defer and module scripts run after close() resolves, one per task` 单子
  测挂）＋3 新 F（async/defer 语义）＋老 3F 转 Pass。
- **保持恒定**：tt-report-only / tt-reporting 两页级 T 恒定；其余页零漂移。
- **新页级 T**：blocking-script 4 子测挂起（trickle 坍缩＋write-after-
  closed 判据，见上）。

净计分（fyi 口径）：dp 语料 +14P、页级 T 6→4、子测级 T +1。真实修复面
＝17 子测转绿＋3 页解锁；暴露面 45F＋残余 12F 为 B 层下一刀素材（与转绿
同族 blocked 语义精细面）。

### dom 保险腿（CLEAN，零回归）

NEW bin `892edfc4` 全 dom 腿（/tmp/k369-dom-new-full.log，8.37MB，rc=0，
06:12–06:26 完跑）对基线 bat368-final-dom（60529P/130F/6T）：
**60488P/130F/6T＝F 集逐字恒等**（comm 双向空集＋sed 归一 diff exit 0
双法验证＝P2F=0）＋页级 T 集恒等（6 行逐字同，两页 F/T 行数 6=6）。
ΔP=−41 全落 Range-mutations 双页已知贴预算截断抖动带（dataChange
972→942 −30、replaceData 955→944 −11；±150 双峰带内）；非
Range-mutations 页逐页 dP 全零，newP 0。

### 挂账补充（trickle pipe recon）

全族外链请求形 `slow.sub.js?pipe=trickle(d0.1–d0.5)`（wptserve pipe 延迟
投递）；runner 仅三条专用 trickle.py 路由（xhr/fetch/xmldecl），静态臂无
通用 `?pipe=` 机制——site.rs:496 在册「trickle pipe 不可复现」。静态臂
`wpt_pipe_status`/`wpt_pipe_headers` 已在 dispatch 同位消费 query（mod.rs
静态臂），补 `pipe=trickle(dN)` hold-response（延迟后整体投递即可满足
slow.sub.js 族「write 后未装载/close 后装载」窗口断言；分块逐字节投递非
必需）＝B 层首刀落点。

## 挂账（B 层下一刀）

- trickle pipe 支持（F7 深项）：挂起 4 子测＋close-waits 族窗口断言的
  共同前置。
- write-after-closed 语义：close 完成后 write 应 reject
  （promise_rejects_js 判据面），现实现行为待核。
- blocking-script 残余 12F：blocked 解析序精细面（out-of-order fetch、
  own-stream write、404 后解析、live-document stylesheet 面）。
- close() 意外 resolve 副缺陷（probe D 观测：blocked 下 closePend 提前
  resolve）——sink close 早退路径。
- part15-positional.js 2552 行超 2000 行限（HEAD 已 2267，既有超限；本刀
  +285）——按职责拆分另立任务。

## 刀k370（2026-12-14）：trickle pipe 支持——static 臂通用 `?pipe=trickle(dN)`

机制：runner fetch bridge 全量投递（无流式分块通道），以 hold-then-send
等价上游 pipes.py `trickle(delay, chunk_size)`（wpt pin 31597693）——
script fetch 在延迟窗内保持 pending（解析器 blocked 语义不变），body 延迟
后整体到达，满足「write 后未装载 / close 后装载」窗口断言。实参
`d0.3`/`d=0.3`/裸数均接受，多 token/多实参取最大延迟，5s 上限护栏。
落点：testharness.rs `wpt_pipe_trickle_delay`（wpt_pipe_status 邻位）＋
mod.rs 静态臂 `wpt_nul_header_gate` 前按延迟 sleep；site.rs:496「trickle
pipe 不可复现」在册撤销。

判读（NEW bin k370 对 bat369 dp log 逐字对账，/tmp/k370-*）：

- pending-text solo 26P/0F rc=0——k369 收口面零漂移。
- dp 全腿电池 3213P/241F/4T vs 3214P/242F/4T：**P2F=0、页级 T 集恒等**；
  唯一漂移＝blocking-script 两子测转挂起（结果行 27→25）：
  ①「Removing iframe while stream is blocked on external script does not
  crash or execute scripts」（基线 Pass＝trickle 坍缩下脚本瞬时装载、
  「blocked on external script」前提空洞化下的空洞过）；
  ②「streamHTMLUnsafe: close() waits for a pending parser-blocking script
  and remaining input」（基线 F）。
  真时序窗还原后两者 promise 永不 settle＝**blocked-stream 的 close/abort
  settle 语义未实现**，与挂账 close-waits 族（write-after-closed reject
  挂起）同根，B 层共同根新落点：blocked-stream close/abort settle。
- 其余 10 个 trickle 面（reentrancy/defer-async/tt 外链族）逐字零漂移。

计分口径：−1P/−1F、T 恒等（净近零）；实质收益＝窗断言面从「时序坍缩假
信号」转「真实挂起」，B 层语义修复的前提就位。证据
k370-verify/{bat370-dp-full,bs,pt-solo}.log.gz。
