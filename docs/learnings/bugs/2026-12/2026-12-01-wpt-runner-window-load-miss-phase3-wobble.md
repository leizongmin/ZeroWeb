---
date: 2026-12-01
modules: tests/wpt-runner, crates/engine
---

# wpt-runner 窗口 load 丢失致整页 Timeout wobble（phase 3 死态签名）

## 问题描述

电池 dom 腿偶发 `Timeout dom/interface-objects.html :: dom/interface-objects.html` 整页 Timeout：该页 23 个子测全部 Pass 且逐行打印在案，但多一行页级 Timeout。同一二进制 solo 页过滤复跑必不复现，易被误判为当前刀面 REG。

## 根因分析

死亡消息内嵌 harness 状态是判别签名：

```
testharness completion callback was not called (… state={"loaded":false,"pending":0,"phase":3,"tests":23} …)
```

链条：vendored `resources/testharness.js` 的 `phases` 为 `HAVE_RESULTS:3 / COMPLETE:4`；窗口 `load` 事件若未派发，`test_environment.all_loaded` 恒 false → `tests.complete()` 不执行 → phase 永卡 HAVE_RESULTS(3)。runner 侧终态判据（`harness_probe_is_terminal` 三臂）全部要求 phase 4 或 completion 回调旗标，探针于是空轮询到案级墙钟超时；runner 超时路径把已收 partial results 与页级 Timeout 合并返回（`testharness.rs` case 循环 deadline 分支），故子测零丢失而页级翻红。另外探针 JS 的 complete 闭包臂 `st.phase === 3 → complete:true` 把 HAVE_RESULTS 误配为终态号——runner 侧不采信该真值，仅产生多余轮询，掩盖不了 phase 4 缺失。

本质是 shim 导航/生命周期域的窗口 load 派发竞态（非确定、与刀面语义无关）。

## 解决方案与判读纪律

电池判读遇整页 Timeout 按三证闭合为 wobble、不改码：

1. 核该页子测行是否逐行恒等且全部在案（零丢失）；
2. 核死态签名是否 `loaded:false / pending:0 / phase:3 / tests==子测数`；
3. tally 历史 `/tmp/*-leg-*.log` 基线（2026-12-01 实测 8 例横跨 s10k97→k117i 约 60 腿，基线率 ~13%）。

修复方向（挂账 runner 域独立刀）：`harness_probe_is_terminal` 补「phase 3＋pending 0＋tests==results」终态臂可消掉案超时空转；窗口 load 丢失真根因在 shim 导航/生命周期派发域，需独立定位。日志计数一律 `LC_ALL=C awk`（grep 对个别日志静默零输出，见既有先例）。
