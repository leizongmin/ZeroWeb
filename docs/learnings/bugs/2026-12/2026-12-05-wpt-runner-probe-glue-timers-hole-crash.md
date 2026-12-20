---
date: 2026-12-05
modules: wpt-runner
---

# wpt-runner 探测环胶水裸读破表致整页 wholesale Fail——页级 Fail 行可能不是页面语义失败

## 问题描述

`window-named-properties-object.html` 在 webidl 电池以**页级行**挂账：

```
Fail webidl/ecmascript-binding/window-named-properties-object.html
  Script error: Runtime error: TypeError: Cannot read properties of undefined (reading 'at')
```

零子测行。形似页面语义失败（残池按页归因），实为 runner 基建 crash——页面内容从未被 harvest。

## 根因分析

- runner 探测环（`take_probe`）的 timer_stub/探针胶水（`tests/wpt-runner/src/testharness.rs`）在四处对 `globalThis.__zw_timers` 做 `.at` 裸读：stub 二分插入 `timers[mid].at`、fire 泵 `timers[0].at`、探针 complete 环 `timers[i].at`、探针 due_timer `[0].at`。
- 页侧污染可在队列留 **undefined 空洞**（实证指纹：completion 时 `[0]=hole`＋`__zw_pending` 残 `__zwtid:2`，即 shim setTimeout 经 stub 正常 arm 后条目被某方置换；空洞写者未定谳，见 master.md 刀190 FIXME）。任一裸读撞洞 → `execute_script` Err → take_probe Err → 整页 Fail 映射。
- 定位手段：临时探针页逐层二分（植 `[undefined]` 的钉面页修复前首个泵轮即炸，栈帧直接点名 `globalThis.__zw_fire_due_timers`）；`add_completion_callback` 插桩＋向 `__zw_harness_results` push trace 行可在 completion 后把状态带回 harvest 通道（普通页内快照取不到——探测发生在页脚本之后）。

## 解决方案

五站点守卫（刀190，commit b38d10493）：stub 二分空洞按 +∞、clearTimeout 跳洞、fire 泵 `while (timers.length && !timers[0]) timers.shift()` 排干队首空洞后照常派发（洞后真实条目不丢）、探针 complete 环跳洞、due_timer 前置 `!!`。常驻回归钉 `polluted_timer_queue_survives_probe_pump_k190`（植 `[undefined]`＋vendored 真 harness＋async_test setTimeout(10)，断言 1 Pass 命名行）。

## 避免方式

- 电池判读遇**整页 Fail 行＋栈帧列号单行形（`:1:NNNN`）＋零子测行**，先疑 runner 探针/泵胶水 crash，再做页面语义归因；`F 构成 comm` 对此类页是盲的（整页已死无行可比），须配 T tally＋ΔP 闭合。
- runner 域胶水新代码对 `__zw_timers`/`__zw_pending` 等页侧可污染的全局表，一律先判条目存在再读字段。
