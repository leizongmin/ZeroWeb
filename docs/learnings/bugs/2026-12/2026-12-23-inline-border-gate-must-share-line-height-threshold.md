---
date: 2026-12-23
modules: zero-engine
---

# 单行 inline 边框门必须与背景门共用 line-height 阈值

## 问题描述

morning.work 文章页的 `strong` 和链接使用 `line-height: 1.75` 与 `border-bottom: 1px dashed`。布局盒已经包含 1px 底边，但 ZeroWeb 截图里底边整段消失。同一页在默认 `line-height` 下，单行 inline 边框可以画出来。

## 根因分析

绘制层用 `content_height > 1.5 × 阈值` 判断 inline 是否跨行。背景门已经把阈值升到 `max(font-size, 自身 line-height, run 行高)`，边框门仍只比较 run 行高。流内 `span` 的 `text_node_line_heights` 为空，阈值退回 `1.5 × font-size`。`line-height: 1.75` 的单行盒因此被当成多行：box-level 边框被抑制，fragment 边框门又按自身 line-height 判定未跨行，两条路径都不画。

跨行后的 fragment 路径还有第二个问题：旧实现一律 `add_fill`，`dashed` / `dotted` 被画成实心条。

## 解决方案

边框抑制门与背景门、fragment 门使用同一 `ml_gate_lh`。片段边框按 `border-style` 画虚线或点线，其他样式保持填充。回归测试覆盖 `line-height: 1.75` 的单行 dashed 底边，以及折行后仍输出 dashed stroke。
