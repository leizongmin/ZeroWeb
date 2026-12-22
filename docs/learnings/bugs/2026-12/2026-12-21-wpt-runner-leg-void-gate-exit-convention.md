---
date: 2026-12-21
modules: wpt-runner, rally-battery
---

# zero-wpt-runner 批跑腿退出码约定与电池 VOID 门收窄

## 问题描述

k495 刀落库电池 r2 新增「leg VOID 自门：EXIT≠0 即 ABORT」，A 臂 sanitizer-api 腿完跑后
rc=1 被判 VOID，整批六腿误中止。该腿实际 57/57 页枚举完整、结果行齐全
（P=3424/F=226/T=4，自然耗时 924s）。重发 r3 前需先分清哪些非零退出码是正常形。

## 根因分析

`tests/wpt-runner/src/main.rs` 的 `run_observers_cmd` 是 corpus 批命令
（sanitizer-api / trusted-types / xml / webidl / clipboard-apis / fullscreen 等同族）
的统一出口，退出码约定写在源码与命令 doc 注释里：

- 任一子测非 Pass 或用例集为空 → `exit(1)`；
- 其余正常完成 → `exit(0)`。

因此 **F>0 的完跑腿 rc=1 是设计内正常形**，不是崩溃也不是缓冲丢失。r1 的真 VOID
签名是另一回事：guard 预算杀（rc=124）时 runner 的判读输出还在进程缓冲里未落盘
（P/F/T 全零），是「结果不可信」而非「退出码非零」本身。r2 把 r1 的个案
（rc=124＋零输出）过度概括成「rc≠0 即 VOID」，把完跑腿误杀。

## 解决方案

电池 leg 门按签名分派，不以 rc 单变量裁决：

1. `rc∈{124,137}`：预算杀，判读行可能未刷 → VOID，整批中止；
2. `rc≠0 且 P/F/T 结果行全零`：flush 丢失（r1 实证形）→ VOID；
3. `rc∉{0,1}`：意外崩溃/配置错（101=panic、2/3=runner 配置与枚举错）→ ABORT；
4. `rc∈{0,1}` 且结果行非零：完跑，`EXIT=$rc` 照记进 summary，进判读。

判读侧（GONE/NEW-F/T parity 门）只依赖结果行内容，与 rc 解耦；rc 只用于区分
「腿是否完跑」。同类教训：判读前先读命令源码的退出码与输出契约，不靠单次事故
样本归纳（2026-10-05 exit_on_failed_or_empty 空集 rc=1 被误诊崩溃为同族前科）。
