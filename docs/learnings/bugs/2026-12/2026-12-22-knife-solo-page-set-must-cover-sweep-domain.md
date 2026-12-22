---
date: 2026-12-22
modules: engine,wpt-runner
---

# 刀面 solo 门页集须覆盖刀面波及语料域，窄页集全绿≠全域无回归

## 问题描述

k508 DPU 通道接线刀（template-for）的 solo 门链三轮（r1/r1b/r1c）都只跑目标页 `template-for-multiple-cases.html`（filter 窄页集）＋domparsing 邻域，三轮全绿。落库前 A/B 电池的 `the-template-element/` 全域腿兜出 NEWF=1：`stream-append-has-invalidation.html :: :has() invalidation when streaming <template for>`——HEAD 绿、刀 bin 红的真回归，solo 三轮全没跑过这个页面。

## 根因分析

- 刀面改动是共享面（part15 k476 streamed finalize 摘除臂），其消费语料域＝整个 template-for 家族页集＋domparsing stream 面，远大于靶页 multiple-cases。
- solo 门以靶页计数带宽（如 90±2F）为门，隐含假设「刀面只影响靶页」；对共享臂改动不成立。
- 电池全域腿（dir filter）是兜底网，但门链不应依赖兜底——三轮 solo 假绿浪费了迭代轮次，回归差点带进落库。

## 解决方案

- 刀面验证门链必须包含一个「刀面波及域」全域腿＋对 HEAD 基线的 face-diff 零 NEW-F 门（k508-r1d 门形：tmplelem dir 腿 vs 同轮电池 A 臂日志 `comm -13` 零差）。
- 窄页集计数门保留，作靶面收敛度信号；全域 face-diff 作回归门。两者互补，不可互替。
- 对拍基线优先取同轮电池 A 臂日志（同乘数同环境），比 census 历史快照漂移小。
