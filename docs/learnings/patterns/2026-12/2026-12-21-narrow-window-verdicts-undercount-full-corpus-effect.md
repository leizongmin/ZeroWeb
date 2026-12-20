---
date: 2026-12-21
modules: testing, zero-wpt-runner
---

# 窄窗腿判决低估全语料累积效应——计划量只能用 census 全量口径

## 问题描述

k478 十域 census（2026-12-21）发射前，基于 12-10 后诸刀的电池/solo 腿账本（每刀「+NP 零 P2F」）推算全语料增量为「合计 ≥+110P，预期 ≈96,540」。实测九腿可比 102,326P（+5,895P），为推算值的 ~50 倍，规划口径严重失真。

## 根因分析

1. **窄窗测量**：solo/battery 腿用 FILTER 页窗口或单域子集验证一刀，`+NP` 只覆盖窗口内页。修复的页级效应（如 k443 PI NameChar 补区间 → dom PI 两页 −451F、domparsing stream/setHTMLUnsafe 族 −1,549F、quirks unitless 值面 −556F）落在窗口外，账本不可见。
2. **发射体解锁**：引擎修复后同一页吐出此前不存在的结果行（页面此前早期崩跑/挂死只产出部分子测）。dom 单域页集几乎不变（464→470），但 +692 净新子测行——其中两页 12-10 是 Timeout 挂死页（Range-mutations-dataChange +509），解挂后首次产出全量子测。窄窗账本按「修绿 N 条」计，完全漏掉这类行数增长。
3. **多流合入**：census 度量的是 main 全部流的引擎工作（窗口 1,523 commits），而账本清单只列本 goal 流的刀。

## 解决方案

- 全语料存量/增量对账只能用 census（十域串行 ×3 全量）口径；solo/battery 窄窗判决仅作单刀回归守卫（零 P2F 门），不得外推为存量地图。
- 用窄窗账本外推全量基线前，先核窗口覆盖率；跨 census 对比先核语料枚举构成（页集、补拉切片），否则增量无法归因到引擎 vs 语料。
- 规划「距参考线还差多少工作量」时，用上次 census 的 F 族页级地图（verdict 逐页 FAIL-set diff），不用各刀窄窗 N 之和。

## 实证

`docs/goal/wptfyi-dom/evidence/2026-12-21-k478-census-v2-ten-domain-accounting.md`（页级分解）＋`evidence/k478-census/account-verdict.txt`（权威收账）：九腿 96,431→102,326（+5,895），账本预期 +110。
