---
date: 2026-12-23
modules: zero-engine
---

# 几何列表标记必须跟首行行高，不能固定在 0.3em

## 问题描述

morning.work 文章列表 `line-height: 1.75`、字号 16px，`li` 行盒高 28px。Chrome 的 disc 中心落在行盒中点附近。ZeroWeb 的圆点画在行顶附近，看起来悬在「系统」「桌面」上方。`li` 的 x 和高度已经与 Chrome 一致；纵向起点还差约 1.4px，解释不了圆点相对行顶偏高约 8px。

## 根因分析

文本 marker 已经按 strut 基线放置。disc / circle / square 仍用 `marker_y + font_size * 0.3`，只跟字号，不跟 `line-height`。半行距变大时，文字下移，圆点留在内容顶。

`line-height: normal` 的行盒偏矮是另一件事，不解释文章页这个错位。文章列表写了明确的 1.75。

## 解决方案

几何 marker 的垂直中心改为首行行高的一半。行高优先读 layout 写在 `li` 上的片段行高，没有片段时回退与文本 marker 相同的 `marker_line_height`。多行 `li` 只用首行，不用整盒高度。回归测试锁定 `line-height: 1.75` 时 disc / circle / square 中心接近行盒中点，折行后仍停在首行。
