---
date: 2026-12-07
modules: taffy-local,layout-engine
---

# taffy DetailedGridInfo 消费语义：gutters 是线间隙（n+1 项）、items 是 1-indexed 线号

## 问题

`detailed_layout_info` feature 输出的 `DetailedGridTracksInfo.gutters` 与 `DetailedGridItemsInfo` 的线号语义，按直觉假设消费会系统性错位：gutters 按轨间 gap（n-1 项）解读时全轨坐标左移漂移；items 线号按 0-based track 索引解读时 item 区膨胀或塌缩。css-gaps-1 gap rule 规范算法刀（grid-gap-decorations 032/009/079）三案分别踩中。

## 根因分析

`DetailedGridTracksInfo.gutters` 是**线间隙**数组，n 条 track 输出 n+1 项：`gutters[k]` = 网格线 k 与 k+1 之间的空间，首尾两项是容器缘（恒 0）。轨 i 与 i+1 之间的 used gap 值在 `gutters[i+1]`，不是直觉的 `gutters[i]`。空 grid（无 item）也会输出完整轨几何，032 案（JS 设 repeat(6,100px)＋row-rule、零 item）靠它闭合。

`DetailedGridItemsInfo` 的 `row_start/row_end/column_start/column_end` 是 **1-indexed 网格线号**（`to_one_indexed_grid_line(grid_track_index) = idx + 1`）。占据的 0-based track 区间是 `[start-1, end-2]`（含）：end 线号是末占据轨的**终点线**，track 索引要减 2 不是减 1。减 1 会把末列 item 的右边界查到越界（兜底回 x0，item 塌缩零宽），非末列 item 右边界膨胀一轨（跨轨判定失效）。

## 解决方案

- 轨坐标累加：`pos += sizes[i]; if i+1 < len { pos += gutters.get(i+1) }`。
- item 区换算与 `covers_track`/`spans_gap` 共用同一换算式（`s-1 <= t <= e-2`），避免两处口径漂移——本刀 item_rect 初版与 covers_track 不一致即漏检 spanner。
- 消费侧先探针打印实际数组（空 grid 页 + 带跨轨 item 页各一）再写换算，不要按文档直觉直接消费。

## 验证

grid-gap-decorations 家族 173 案：修复后 12 翻绿零新红；032（空 grid）0.12%、009（spanner）0.00%、079（donut＋visibility 细分）0.01%。
