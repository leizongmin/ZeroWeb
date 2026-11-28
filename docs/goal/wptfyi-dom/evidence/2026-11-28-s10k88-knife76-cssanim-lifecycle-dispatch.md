# s10k88 · 刀76：CSS Animation 生命周期事件派发——shim §5.1 状态机＋引擎 name 移除取消对账＋派发 consult 抑制

日期：2026-11-28　分支：main　bin：solo `8ccf7901`／电池域 `3b2c5a30`（in-run 构建＝post-pull 提交域字节）／A/B 后复核域 `16da194b`（同源行为等价）／B 臂 `6edf3b74`（净树 HEAD-only）——绑定以源码 md5＋行为双证为准（刀75 先例同标准）

## 根因链（探针插桩定谳，全链闭合）

css-animations-2 §5.1 event dispatch 残余 event-dispatch 27F＋event-order 6F（刀75 收账口径），三个独立缺陷层：

1. **引擎层（style 面 cancel 全缺）**：`AnimationClock` 无 animation-name 列表对账——computed `animation-name` 更新后不再出现的名字（style 替换/简写清空/display:none）使动画条目在时钟中失联但永不取消，`animationcancel` 全族不派发。探针（zz-probe-cancel-replace，已删）：`animationstart:a1` 后 style 换 `a2` 仅见 `animationstart:a2`，cancel 缺席。
2. **引擎层（reparse 基线清空吞信号）**：初版 `restore_animations` 整表清空 `prev_name_lists`——「style mutation 与 reparse 同帧」时活泵下轮只见首见登记、变更不可见。**双 clock 证据链**（clk 标签插桩定谳）：静态渲染臂 `apply_animation_overrides` 在 `animation_clock.clone()` 上代为检出 `[a1]→[a2]` 并 PUSH-CANCEL，但该臂事件按设计丢弃（`let _ = (nid, kind)`，t=0 渲染近似）；真身泵基线已被 reparse-restore 清空 → `rec first [a2]`——cancel 两头落空。三地址三实例（…260 加载期静态 clone／…010 活泵／…040 mutation 期静态 clone）逐一对账闭合。
3. **shim 层（API 突变面状态机缺）**：currentTime/finish/cancel/play/pause/playbackRate/effect/timeline 的 idle/before/active/after 相位转移与事件派发未接线（刀74 在案 27F 主面）。

## 刀形（四文件，+745/−35）

**引擎（crates/engine/src/animation.rs）**：`prev_name_lists: HashMap<u64, Vec<String>>` 基线＋`just_cancelled: Vec<CancelledAnimation>`＋`reconcile_name_list()`（首见登记；移除名 → finished 静默跳过、未完成条目移除并推 cancel，`elapsed = clamp(local − delay, 0, actDur)` §5.1 elapsedTime 口径；取消序 = 上一轮列表序 §animation-composite-order）＋`reconcile_absent_elements()`（name 全移除/文档移除元素以空名单对账）＋`drain_just_cancelled()`＋**`restore_animations` 基线按抢救条目重建**（键 = 新文档域、名 = 被抢救实例名——缺陷 2 修复；未抢救元素不建基线无假阳面）。

**引擎（crates/engine/src/pipeline/mod.rs `apply_animation_overrides`）**：`key_to_nid` 扩至全样式集域（name 清空元素已退出 animated 过滤集，NodeId 仍在 styles 须可映射派发）＋逐元素 reconcile 调用＋循环后 `reconcile_absent_elements`＋drain 序 **cancel 置于 start 之前**（§animation-composite-order：同 tick 替换形「旧名 cancel＋新名 start」cancel 先派）。

**shim（crates/engine/src/js_dom_shim/part03.js）**：CSSAnimation 生命周期状态机（槽字段 api/phase/prevIter/rate/hold/anchorCt/anchorAt/pendingPlay/noTl/noFx/styleOvr/skipCompare/q/t/target/key；§5.1 全表：intervalStart/intervalEnd/iteration boundary/after 相位 prevIter ceil 律；coalesced flush 微任务合并比较锚点 ct——排除墙钟漂移，0.1/0.05 vs TIME_PRECISION=0.0005 精确；cancel 与 finished 置负 rate 突变点直排）＋**`__zw_anim_engine_fired` 升级为 consult**（返回抑制位；start：槽已过 before 相位即抑制——reparse 重启迟到 start 串扰；cancel：canceled/idle/**after** 相位抑制——§5.1 事件表 cancel 行仅覆盖「not idle and not after → idle」，after 相位取消静默，display:none after 相位每 tick 重复 cancel 串扰源）＋rate 置负特例 `skipCompare`（突变点已直排 start(iE)，flush 跳过一次比较防 spurious end）。

**script_gen（crates/engine/src/js_dom_bridge/script_gen.rs）**：单事件/批量模板派发前接 consult 返回值（true → 跳过 dispatchEvent 与前缀别名）；批量模板 `_zwIsAnimCtor` 门——transition 派发不受 consult 影响。

## 插桩取证（临时打点，已移除）

ZW76 rec/push/drain 三层打点单页直跑（corpus JSON 通道 stderr 丢弃——直跑 `--json <rel>` 才可见，corpus 相对路径形态 `css/css-animations/<page>`）：`rec prev=["a1"] new=["a2"] → PUSH-CANCEL → drain n=1 keys=[(4294967317,"a1")]`（…040 静态 clone 臂，事件丢弃）＋`rec first [a2]`（…010 活泵，基线清空不可见）→ 修复后 `…010 rec prev/new → PUSH-CANCEL → drain n=1 → push cancel sel=#d` → 探针转绿。

## 判读（solo，bin 8ccf7901）

- **event-dispatch.tentative.html：31P/1F**（刀75 5P/27F → 回收 26）：cancel 全族（replace/cancel()/timeline=null/负 rate）＋引擎排序族 3＋「Negative playbackRate sanity」。
- **event-order.tentative.html：1P/5F**（刀75 0P/6F；**改码前基线 bin 今日复跑＝页级 Timeout `pending:6` 零上报**——A/B stash 法证：本刀后页面完整上报，3F TypeErrors＝页 T 揭显新见面〔getAnimations 空员，setupAnimation 解构 undefined〕，非回归非回收，刀74「页 T 揭显 3F」同族）。残余 5F：伪元素 2（挂账）＋合并 swap 取消序 1（FIXME）＋getAnimations 空员 2。
- 单测：`test_reconcile_name_list_cancel_on_removal`＋`test_restore_animations_rebuilds_name_baseline` 新增绿；animation:: 198 绿＋pipeline:: 325 绿；fmt 零 diff；clippy 零 warning（engine）。

## 电池判读（css-animations 全语料 288 案）

**域与字节**：电池 transcript 由孤儿接续链完整跑毕（fetch 14 目录 missing=0 → `cargo build --release --bin zero-wpt-runner` 22:01:31＝**post-pull 树＝刀76＋对端 clippy 修复 20159aea2**＝提交域字节 → runner 288 案 22:01:35–22:03:59 → 摘要 `fail=431 timeout=8` 与判读提取**精确相等**＝transcript↔构建字节绑定成立）。电池域 bin `3b2c5a30`；solo 判读域 bin `8ccf7901`（pre-pull 刀76，全 solo 判读）；A/B 复核后重建 bin `16da194b`（源码字节恒一、行为等价复证 event-dispatch 31P/1F；同源异 md5 记构建非确定性，无 build.rs 无时间戳嵌入，绑定以源码 md5＋行为双证为准，刀75「fmt 后仅换行为字节」同标准）。并发事故：battery2 与 battery1 的 fetch 并行互致 GitHub 限流（battery2 失败退出，无污染；**battery1 runner 窗口 22:01–22:04 与 battery2 fetch curl/python 重试并发＝墙钟毒化窗**）。

**multiset（vs 刀74 锚 /tmp/s10k86-k74-family.log，288 案双侧）**：fresh 867P/**431F/8T** vs 锚 845P/451F/7T＝REMOVED 31 / ADDED 12，算术闭合（−19）。逐行归因：

- **REMOVED event-dispatch 26＋event-order 1＝刀76 真回收 −27F**。solo A/B 双臂钉测：刀臂 event-dispatch **31P/1F**（8ccf7901 solo×1＋16da194b solo×2＋电池域一致）vs B 臂（净树 HEAD-only，bin 6edf3b74，stash 法证）**5P/27F＝锚形**；event-order 刀臂 1P/5F vs B 臂 0P/6F。
- REMOVED dynamic-changes 2＋both-at-once 1＝**刀75 上游回收**（f0ff6a275 已在构建内，锚 predates 刀75；刀75 收账已记，非本刀增量）。
- REMOVED getComputedTiming localTime 1＝draw 方差（今日双臂 solo 均 Fail 此条＝锚电池抽为异态）。
- **ADDED 12 全排除刀回归**：getComputedTiming 零时长族 9F＝墙钟毒化伪象（机器空闲 solo 四抽 42P/1F 恒等，B 臂同 42P/1F；毒化窗与 battery2 fetch 重叠）；Element-getAnimations keyframes-later＋finished 2F＝页级 draw 方差（刀臂 5/5＋4/4 Fail，**B 臂 4/4 同 Fail**＝非刀致，锚单抽 Pass 为异态）；页级 T 1＝load 伪象（solo 完形 0T 16P/6F）。

**净归因：电池域 −27F 零回归**（event-dispatch 27F→1F、event-order 6F→5F）。

**A/B 法证纪律记录**：两次 stash 往返（push 4 文件→B 臂重建→solo→pop→md5 备份对账全等恢复→刀臂重建→行为自证）；B 臂行为学自证＝event-dispatch 回落 5P/27F（排除 rlib 混链误归因）。

## dom 腿零漂移（判读域 bin＝16da194b，构建 0.19s 缓存＝字节稳定复证）

`make testharness-dom`（guard 900s）：**57,763P/10F/6T** vs 刀75 锚 57,751P/10F/6T：

- **T 名册 6/6 逐页同名恒等**：EventListener-incumbent-global ×2＋cross-origin-named-access＋Range-mutations ×2（replaceData/dataChange）＋abort-signal-any-crash。
- **F 名册恒等（10＝events 5＋nodes 4＋traversal 1）**：events＝no-focus-events-at-clicking-editable-content-in-link／keypress-dispatch-crash／click-on-absolute-pseudo／EventListenerOptions-capture／Event-timestamp-cross-realm；nodes＝remove-and-adopt-thcrash／MutationObserver-document ×2／Document-URL；traversal＝TreeWalker-acceptNode-filter-cross-realm-null-browsing-context。
- **P +12＝Range 截断带噪声**（刀75 P +10 同带先例；F/T 构成恒等排除实质漂移）。

**dom 腿零漂移成立 → census 84,781 维持，距 DC-3 校准线 ≥94,093＝9,312**（cssanim 族面 −27F 不入 dom 头数，刀75 先例）。

## 挂账

- 合并 swap 取消序：同任务连续 style 写合并应用使中间序不可观测，需 per-mutation 中间样式对账（event-dispatch「The order of the cancel events follows the relative positions」1F，reconcile 文档 FIXME 在案）。
- 引擎 finish 后 mark_finished/移除同步（shim finish 后引擎按活跃条目墙钟重启动——consult 抑制兜底但每 tick churn）；display:none 每 tick 重建 churn 同源。
- 伪元素动画浮出（event-order 2F）、animation-timeline 槽位、event-order getAnimations 空员 2F 考古（页 T 揭显面）。
- animation.rs clippy 既有 warning 4407/8550：已由对端流 commit `20159aea2`（刀56-75 窗 clippy 门禁修复）收口，本刀收账时已在 HEAD。
