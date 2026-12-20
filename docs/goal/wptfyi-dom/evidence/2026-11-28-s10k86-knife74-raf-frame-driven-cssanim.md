# s10k86 · 刀74：帧驱动 rAF opt-in 接入 cssanim 腿＋probe 循环帧驱动臂 spec 步序重排

日期：2026-11-28　分支：main　bin：`2409ad3b59ff111beb6feafcdc854199`（工作树 cargo 直构；发射锚即此字节）

## 刀形

- **ⓐ′（R3254-KP4 机制复用）**：`ZW_TESTHARNESS_RAF_FRAME_DRIVEN=1` 在 `testharness-css-animations` Makefile target 设旗（keyboard/html-semantics 入口先例，Makefile:337/1331 同款）。
- **probe 循环帧驱动臂重排**：`pump_animation_events` 闭包化，帧驱动臂序＝pump → `__zw_raf_tick` → observer tick；OFF 臂保持既有 observer → pump 原序（diff 逐字节保序）。
- **reftest 审计闭合（OFF stub 不动的依据）**：`apply_scripted_dom_mutations`（reftest_scripts.rs）在脚本阶段同步完成——V8 execute 末 microtask checkpoint 排空 then 链（136 行注释）、setTimeout 经 microtask 立即跑（307 行）、recorded mutations 一次应用（336-365）、422 行 caret 惰性拉取在「同步 rAF stub 泵」后；**无独立截图等待循环**。ⓑ 帧间隔节流／ⓒ shim 自产事件两候选同险出局。

## 刀73 定谳 race 断裂的补全逻辑

tick 先行时（旧行序）：probe 拍内 `waitForAnimationFrames(2)`（testcommon `fastEventsTimeout`）恰在本拍第 2 帧 tick 耗尽窗 → EventWatcher `timeoutPromise().then(timeout)` 的 timeout 断言先于同拍 pump 产生的 animationstart 派发 settle → `assert_true(waitingFor.types.length === 0, 'Timed out waiting for animationstart')` 恒假超时（testharness.js EventWatcher 1010 段：timeout 首卫 `if (!waitingFor || waitingFor.resolve !== resolve) return;`——事件先 resolve 则 waitingFor=null 静默让位）。

泵先行（新行序）贴 spec：HTML § updating the rendering 处理模型步序＝「update animations and send events」（css-animations-1 § 4：animationstart/end/iteration 在渲染更新边界派发）→「run the animation frame callbacks」→「run the intersection observer steps」。

## A/B 判读（同 bin solo 双臂；电池基线 844P/431F/10T 为页预算浮动族不可比锚）

| 臂 | cases | P | F | T |
|---|---|---|---|---|
| OFF（同 bin，solo） | 123 | 846 | 449 | 9 |
| ON（旗，solo） | 123 | 845 | 451 | 7 |

multiset comm（失败行全 multiset）：**REMOVED 12 ／ ADDED 11**：

收益（ON 侧）：
- **event-dispatch.tentative.html 3 子测 F→P 翻面**：`Idle -> Active`／`Active -> Idle, display: none`／`Active -> Idle -> Active: animationstart is fired by restarting animation`。定向单页旗跑 2P/30F（ledger solo 形）→ **5P/27F/0T** 完整跑完。
- **Element-getAnimations.tentative.html 页级 Timeout 消失**（刀71 挂账「Element-getAnimations 页 hang 刀71 前既有」）——页从 T 收敛为完整跑完。
- **event-order.tentative.html 从页 T 揭显**：T → 完整跑完显 3F（Start/iteration 时序、Iteration/end 时序、Start/end 同时派发排序）＝揭显非回归（此前被页 T 掩蔽）。

代价（ON 侧，全归次级簇同域）：
- **Element-getAnimations-dynamic-changes.tentative.html 3 子测 P→F**：`Only the startTimes of existing animations are preserved`（首断言 `New Animation is prepended to start of list` 失＝`animations[0] !== animation1` 不成立）／`Animations are removed from the start of the list while preserving...`（`List of Animations was trimmed expected 1 but got 2`）／`Animation state is preserved when interleaving...`（`assert_not_equals ... got object CSSAnimation`）＝**shim CSSAnimation 对象身份跨拍翻搅**——帧驱动真拍间 engine 每拍 re-style 下 shim 动画对象身份不稳定；坍缩时钟 stub（OFF）下不可见＝**揭显的既有缺陷面**，与 27F 残余（currentTime/ready/cancel/finish 未接线，part03.js 17902 段＋18538「事件生命周期派发引擎侧未接线」注记）同域 → 刀75 候选刀位。
- Element-getAnimations `getAnimations for both CSS Animations and CSS Transitions at once` P→F（同对象身份域）。

族面净变化：P −1／F +2／T −2（solo 噪声级，含页预算截断带漂移行）；dom census 面零接触（dom 腿不设旗）。

## OFF 恒等实证（census 锚面）

dom 腿（`testharness-dom`，同 bin solo）：**57,741P／10F／6T，失败行 multiset vs 刀72 电池腿（57,766P/10F/6T，指纹 dae17a6482dc）＝REMOVED 0／ADDED 0 恒等**；P −25＝Range-mutations 双页截断带（刀72 已知噪声 ±25/−6 同款）。census 84,781 维持，距 DC-3 校准线 ≥94,093＝9,312。

## event-dispatch OFF solo 形注记

OFF 臂定向单页两跑均 16F+1T（页级 T，`testharness completion callback was not called` pending:16）＝刀72 已在案 30s 内部超时边界 flake 的 solo 截断形；旗跑同闭包路径完整 32 子测＝非本刀改动面（OFF 臂 diff 逐字节保序＋旗跑证明共享闭包工作）。

## 检查

- `cargo fmt --all -- --check` 零 diff。
- `cargo clippy -p zero-wpt-runner --all-targets`：runner crate 零 warning；依赖面既有 warning＝`crates/engine/src/animation.rs:4407` collapsible-if（本刀未触 engine，未顺手修，挂 clippy 收口轮）。
- `./target/test-guard --compile-first … -- cargo test -p zero-wpt-runner`：**329 passed / 0 failed**（76 ignored）。
- 常驻回归＝`make testharness-css-animations`（旗设于腿级，电池链 leg cssanim → make target 同路径生效）；event-dispatch 3 翻面子测＋Element-getAnimations 页完成为修复见证行。

## 刀体

- `tests/wpt-runner/src/testharness.rs`：probe 循环 `pump_animation_events` 闭包化＋帧驱动臂 pump→tick→observer 重排（+53/−19 段内）。
- `Makefile`：`testharness-css-animations` 设 `ZW_TESTHARNESS_RAF_FRAME_DRIVEN=1`（+7/−1）。

## 下一步（刀75 候选）

shim CSSAnimation 生命周期接线（part03.js 17902 DocumentTimeline 段＋18538 合成对象段域）：currentTime/ready/pending/cancel/finish 真钟语义＋对象身份跨拍稳定 → event-dispatch 27F 残余＋dynamic-changes 3F＋both-at-once 1F＋CSSAnimation-* 各页（canceling/pausing/playState/ready/startTime/finished 等）。挂账：tt 语料 `zz-s10k28-inline-gate-probe.html` 残留探针页（2P）下刀顺带清理。
