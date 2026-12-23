---
date: 2026-12-24
modules: zero-engine
---

# collapse 表格的圆角外框要靠 overflow 圆角裁剪，不能只改写铺满裁剪窗的 fill

## 问题描述

morning.work 文章表写了 `border-collapse: collapse; border-radius: 8px; overflow: hidden`。Chrome 外框是约 8px 圆角。ZeroWeb 外框是直角，左上立刻出现 `#d8dce0`。表几何已经接近，差在绘制。

对照探针：同样的 collapse 表，Chrome 在 `overflow: hidden` 和 `overflow: clip` 下都圆角；`overflow: visible` 时两边都是直角。所以圆角来自 overflow 对后代的裁剪，不是表自己的 background。

## 根因分析

collapse 表自己不画边框，外框是格子的 1px 边框和表头背景。这些都是后代 fill。

旧实现有两处缺口叠在一起：

1. `overflow_clip_radii` 只在任一轴为 `overflow: clip` 时返回半径。文章表用的是 `hidden`，圆角裁剪根本没开。
2. 即便开了 `clip`，`clip_fills_to_rounded_rect` 只把「两条邻边与裁剪边重合、且半径装得进 fill」的矩形改写成圆角矩形。1px 边框条装不下 8px 半径；内缩 0.5px 的表头背景又不与裁剪边重合。旧 `clip` 路径会把 1px 顶边改写成半径 8 的圆角矩形，角上边框被吃掉，表头底色露出来。

`border-radius` 单独不能裁后代。只给表盒画圆角背景也不够，因为表背景是透明的。

## 解决方案

非 `visible` 的 overflow 轴都走圆角裁剪半径。触及裁剪角且半径装得进 fill 的矩形仍改写成圆角矩形，保住既有 R5201 用例。其余切入圆角的 fill 与圆角多边形求交，改发 `path_fill`。回归测试锁定 collapse 表在 `hidden`/`clip` + 8px 半径时表原点不再是边框色，`visible` 或半径 0 时仍是直角。

CPU `path_fill` 目前是扫描线硬边，角上没有 Chrome 那种抗锯齿。这是光栅缺口，不是半径算错：探针图元里顶边弧在 y=0 接到 x=8，与 8px 半径一致。
