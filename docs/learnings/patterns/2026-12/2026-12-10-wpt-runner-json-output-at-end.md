---
date: 2026-12-10
modules: wpt-runner, test-guard
---

# zero-wpt-runner `--json` 只在结束时整段输出——截断即零数据

## 问题描述

用 `test-guard --time-limit 900` 包裹 `zero-wpt-runner testharness-csp --json` 跑 CSP `script-src` 大目录样本（~78 个 html 用例，多个 `<meta name=timeout content=long>` 页）。15 分钟窗口被 test-guard 截断，但结果 JSON 文件为 0 字节——不是部分结果，而是完全没有输出。

## 根因分析

`run_observers_cmd`（tests/wpt-runner/src/main.rs）的 JSON 输出是所有 case 跑完后**一次 `println!` 整段序列化**。文本/TAP 模式逐案逐子测试打印，截断时至少留下已完成部分；`--json` 模式没有任何增量输出，进程被杀 = 零字节。此外 runner 不向 stderr 打 per-case 进度行，`--json` 模式下 stderr 为空，无法从旁边判断跑到哪了。

给采样跑估预算的依据：CI sec 分片（ci-shards.yml）实测 csp+mixed-content+secure-contexts 全套 ≈76 分钟（time_limit 7200）；单 `script-src` 目录本地 --jobs 6 超 15 分钟、--jobs 10 约 5 分钟。

## 解决方案

- 采样大目录时按 CI 分片预算放大 `--time-limit`（保底 CI 实测 ×1），宁可跑满也不要卡着默认 900。
- 需要进度可观察时用文本模式或 `--tap` 试跑估时，正式出数再 `--json` 重跑。
- 后台等待 runner 进程结束时，等待循环的 `pgrep -f "<模式>"` 会匹配**等待循环自身**的 bash -c 命令行（模式字符串出现在其中）——判断进程存活需让模式避开自身 cmdline，或改按 pid 文件/输出文件大小判据。
