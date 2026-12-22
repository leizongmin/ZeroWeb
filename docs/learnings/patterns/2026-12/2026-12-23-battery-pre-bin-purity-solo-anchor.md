---
date: 2026-12-23
modules: tests/wpt-runner
---

# 电池 PRE bin 纯度 solo 锚验与落库组合态补盖

## 问题描述

A/B 电池（PRE bin vs POST bin 面集恒等门）存在两类平凡恒等假 PASS 风险：

1. PRE bin 被刀面字节污染（构建时刻晚于刀面入树）：PRE≈POST，面集恒等平凡成立，电池零判别力还输出 PASS。
2. 判读后 rebase 并入兄弟流提交：已判 bin 早于组合树，电池结论对实际落库对象失配。

k520 电池 attempt-1 已发生过一次假 PASS（run() 参数位移致全腿空跑 + 空集平凡恒等）；attempt-2 起 PRE/POST md5 硬锚 + 腿空跑硬门已补，但「PRE 含刀面」与「判读后组合」两类风险仍需主动锚验。

## 根因分析

面集恒等门只能证明「两臂无差异」，不能证明「两臂有判别力」。判别力必须由外部锚（已知预期差异的页面）单独供给：

- PRE bin solo 目标页应复现修复前锚（如 k520 caret 页 12P/2F）；
- POST bin solo 应复现修复后锚（13P/1F）。
若 PRE 侧直接呈现修复后锚，说明 PRE 被污染，电池立即作废。

组合态风险：rebase 只重写父子关系，本流 diff 不变，但树里混入兄弟流 engine 域提交，两臂判读时的字节组合已不存在于任何 bin。语义交互（如 k509 select 状态机 × k520 hit-test）未被旧 bin 覆盖。

## 解决方案

1. 电池发射前（或判读前），用 PRE bin 对目标页跑 solo，对照修复前锚；同法验 POST 锚。锚选自 `testharness-shadow-dom` 补充池等能真实命中的通道（注意 wc 通道 `RENDER_CONTAINS` 会跳过 caret/几何类页面，池归属先 grep 源码确认）。
2. 落库若经过 rebase 并流：用组合树重建 bin（md5 会变），对目标页 solo + 兄弟流风险域抽查页（如 select 过滤腿）复验锚形；差异面留待下一切片电池以组合态 PRE 形式化补盖。证据落 evidence（solo log 以 bin md5 后缀命名）。
3. 判读 bin 字节绑定照旧：PRE/POST md5 写入电池 log 首行并在脚本内硬门校验，防构建漂移。

实例：k520 familyA 电池 v2（PRE f9c40105 纯度 solo 12P/2F 锚验通过；落库 b0b1d91ce 并入 k509 后组合 bin bc49f55b caret solo 13P/1F + select 抽查无崩溃，见 `docs/goal/wptfyi-dom/evidence/k520-recon/`）。
