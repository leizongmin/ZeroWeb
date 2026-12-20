---
date: 2026-12-05
modules: engine
---

# WPT support 判官形走对象枚举时，实现侧可枚举内部槽是全局假红面（k197a 判读实证）

## 问题描述

刀197a 落地 DOMMatrix 族后，DOMMatrix-002 仍有 13F 未翻：`assert_equals` 报 expected/got 数组**内容完全相同**却失败；同轮 invert 族（invert-invertible 6F＋invertSelf 4F）报 `[1, -0, …] vs [1, 0, …]` 型数组比较失败，DOMMatrix-003 flip 面 19F 仅翻 16F。三组症状分布在三个页面，与「构造器内部槽」表面无关。

## 根因分析

`css/geometry/support/dommatrix-test-util.js` 的 `checkMatrix` 以 for-in 遍历 **expected 实例的可枚举成员**构造比较集。实现的内部槽 `_m`（Float64 数组）/`_2d` 若可枚举，就进入比较集，退化成数组级 `assert_equals`：

- DOMMatrix-002：expected/got `_m` 逐位相同但 assert_equals 对数组走恒等/深比较语义 → 恒等假红。
- invert 族：数组比较暴露 `−0 vs 0`、NaN 语义差异——而 checkMatrix 本来的逐分量 epsilon 比较对 `−0≡0`、`NaN≡NaN` 都能通过。即假红面把本可判等的分量比较替换成了更严的数组比较。
- 一处修复（两 ctor 内部槽改 `defineProperty` 不可枚举）连带翻掉三个页面的 F：判官形是 support 文件级的，不是单页的。

## 解决方案

实现侧内部槽一律 `Object.defineProperty(this, '_m', { value, writable: true, enumerable: false, configurable: true })`。判读纪律：

- 「数组内容相同却 assert_equals 失败」或「`-0` vs `0` 数组比较失败」→ 先怀疑 support 判官走枚举、实现侧内部槽可枚举，再查比较算法本身。
- 修一处枚举性后，逐页残池对账要**预期连带翻面**（k197a 实证：修 DOMMatrix-002 的 13F 连带翻 invert 族 10F＋DOMMatrix-003 3F）——这不是迁移，ADDED=0 仍闭合；残池归因按页级 F 集实算，不按实现改动面外推。
