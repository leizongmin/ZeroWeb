---
date: 2026-12-18
modules: wpt-runner
---

# wptfyi solo 复跑对质 CI 快照必须用单进程整套件通道

## 问题描述

css-values 周快照回落挂账（12-08 9,383 → 12-14 9,156 → 12-15 9,213）用本地 corpus 脚本逐案复跑三树臂定谳：12-08 树、12-15 树、HEAD 树全部 8,378 pass 逐字节恒等——引擎零位移。但本地 8,378 与 CI 12-15 的 9,213 差 −835，缺口无法用树态解释。

## 根因分析

两条通道的子测试宇宙不同：

- **CI weekly.yml wptfyi-coverage**：`zero-wpt-runner testharness-css-values --json` 一条命令整套件**单进程**跑完。
- **本地 corpus 脚本**（`run-css-testharness-corpus.sh`）：每案**独立进程**＋外部 90s 墙钟。

css-values 实测：单进程模式 283 文件 9,806 子测试 9,337 pass；per-file 模式同 283 文件只有 8,791 子测试 8,378 pass。差 −1,015 子测试/−955 pass **100% 收敛到单页** `css/css-values/calc-size/animation/calc-size-height-interpolation.html`（per-file 塌成 0/1，单进程 955/1,016）——一个时序敏感的动画采样页携带全套件 ~10% 价值，其余 282 文件双模式逐字节恒等。css-align 之前 solo 复跑与 CI 恒等（2,858 vs 2,860）纯属该套件没有模式敏感页，掩盖了通道差异。

## 解决方案

- solo 复跑要和 CI 快照对质时，复刻 CI 跑法：`ZW_SCRIPT_TIMEOUT_MS=90000 ZW_CORPUS_CASE_TIMEOUT_SECS=30 zero-wpt-runner testharness-css-<suite> --json` 单进程整套件（证据 `.acceptance/wptfyi-css/css-values-recon/cimode.sh`）。
- corpus 脚本 per-file 模式只用于逐案断点续跑和 per-file diff，其绝对值**不可**与 CI 快照直接相减。
- solo(per-file) 与 CI 出现大致恒定的大缺口时，先怀疑模式敏感页，用 ci-mode 单页验证（本例缺口 835 ≈ 单页 955 的 CI 环境折扣）。
- 同族坑：快照间 covered_files 变化（12-08 256 文件 → 12-14 283 文件，k335 语料升级）本身就是代差，跨代 zw_passes 不可直接差分。
