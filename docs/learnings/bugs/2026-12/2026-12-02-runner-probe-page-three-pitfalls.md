---
date: 2026-12-02
modules: wpt-runner
---

# runner solo 探针页三坑：参数序、skip 字面门、rAF 采样

## 问题描述

k233b 用自建探针页勘形 transition override 行为时连续三轮 pages=0 或全臂同红，与电池真页行为矛盾：

1. `zero-wpt-runner testharness-css-values p4.html --json` 返回 0 页，无报错。
2. 探针页补齐后仍 0 页，`--tap` 同样空输出。
3. 页面枚举成功后，双臂探针全部回端值（BASE 与 GEN 同红），与电池同构造键 GEN 翻绿的事实相悖。

## 根因分析

三个独立坑叠加：

1. **CLI 参数序**：位置参数 filter 必须在 `--json` 之前？错——实测定谳是 `--json <filter>`（flag 先行），filter 放 `--json` 后面时被吞、静默返 `[]`（rc=1 无诊断）。
2. **skip 字面门**：`css_testharness_case_skipped` 要求页面源码含字面 `testharness`（`!source.contains("testharness") → skip`）。WPT 标准页经 `<script src="/resources/testharness.js">` 天然满足；自建探针页漏掉 script 头即被静默跳过，连 `list` 都不显示。
3. **rAF 采样不触发 override**：transition flip 后用 `requestAnimationFrame` 两帧后读 `getComputedStyle`，引擎的 transition override 不命中，gCS 直接回 after-change 值。上游 harness（interpolation-testcommon.js）是同步采样：设 from → gCS 冲刷 → 设 transition 长手属性（Duration/Delay/TimingFunction/Property 逐项，非 shorthand）→ 设 to → **同步**读 gCS。delay −50s/duration 100s 使 progress 恰为 0.5。

## 解决方案

探针页模板三守则：

- 调用形恒为 `zero-wpt-runner <suite> --json <filter>`；filter 用页名唯一子串。
- 页头保留 `<script src="/resources/testharness.js"></script>` 与 `testharnessreport.js` 两行（skip 门字面满足，runner 注入自身 harness）。
- transition 采样照抄 harness：长手属性逐项设置＋flip 后同步读 gCS，不用 rAF。

验证形：双臂差分（修复臂 3/3 PASS vs 基线臂目标键 FAIL＋守卫键 PASS）才算勘形定谳；单臂绿不排除探针自身机制噪声。

## 关联

- k233b 收账（docs/goal/wptfyi-css/master.md 2026-12-02 10:3x 块）：apply 通道 text-indent 纯 calc 形受理。
- 教训同族：`runner-filter-substring-matches`（filter 子串误伤）、`runner-page-path-wpt-data-relative`（cwd 相对路径）。
