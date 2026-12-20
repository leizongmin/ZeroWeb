---
date: 2026-12-05
modules: zero-wpt-runner, testing
---

# runnerbin 门禁红名册先分 PoisonError 与断言红——既有红 panic 的锁中毒级联不入失败集账

## 问题描述

刀189（window.open popup-behavior）门禁腿 `cargo test -p zero-wpt-runner` 两轮跑出 **329P/3F**（r2005_print_tall_framebuffer_env_grows_height 新红），而刀188 门禁为 330P/2F（r2000/r2014 既有恒等）。若按"失败集新增＝本刀行为回归"判读会得出 shim 改动碰坏 print reftest 的错误结论。

## 根因分析

- r2000（基线红，分页断言 panic）panic 时持有共享 mutex，mutex 随即 poisoned。
- 与 r2000 并发调度的 r2005/r2014 后续取锁时 `unwrap()` 出 `PoisonError { .. }` panic——失败输出里**没有任何行为断言内容**，只有 PoisonError。
- 哪个测试先撞毒锁是测试线程调度时序决定的：刀188 的门禁运行里 r2005 恰在 r2000 panic 前完成（绿），刀189 两轮（含与全量腿并行跑的一轮＋收尾后串行复跑的一轮）都排到了毒锁后面（红）。红/绿与代码改动无因果。
- 定谳手段：隔离跑排除毒源——`cargo test -p zero-wpt-runner reftest::tests::r2005`（r2000 不在场）rc=0、1P 全绿。

## 解决方案与避免方式

- 读 runnerbin（或任何并行测试二进制）红名册时先按失败输出分两类：**PoisonError 红（级联）**与**断言红（行为）**；失败集账只记断言红。
- 门禁疑似级联红用隔离单测定谳：把嫌疑测试单独 filter 跑，rc=0 即证明级联。
- 门禁腿与全量腿并行跑会放大调度漂移（但非必要条件——串行复跑同样撞毒锁）；有既有 panic 红在册时，门禁宜等长腿收尾后串行跑并预期红名册在 ±1 摆动。
- 相关：临时索引/构建产物时序坑见 [SIGKILL 投毒构件假红](../../bugs/2026-11/2026-11-04-sigkilled-build-poisoned-artifacts-false-compile-red.md)、[stale binary probe mismatch](2026-12-01-wpt-runner-stale-binary-probe-mismatch.md)。
