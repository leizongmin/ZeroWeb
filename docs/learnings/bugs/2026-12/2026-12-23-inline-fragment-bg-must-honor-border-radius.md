---
date: 2026-12-23
modules: zero-engine
---

# 单行 orphan inline 片段背景必须消费 border-radius

## 问题描述

morning.work 首页文章标题下的 `.item-tag` 声明了 `border-radius: 3px`。Chrome 里标签是小圆角芯片。ZeroWeb 默认 CPU 渲染里，一行多个标签时四角是实心 `#607cd2`，只有单标签行（如「中台」）还能看到圆角。文章页 `#remaining-time` 的 Fedora / MacBook / Linux 三个标签同样是直角，布局 dump 里也是 `content_height=0`。

## 根因分析

`.item-info` 里并排 ≥2 个无元素子节点的 `display:inline` 标签时，Phase A（`ZW_PHASEA_MULTI_INLINE` 默认开）把它们收成 orphan：跳过 taffy，回填 LayoutBox，并放进 `paint_skip`。盒级 `paint_background` 因此走不到，背景改由 R639 片段路径绘制。旧片段路径一律 `add_fill`，不读 `border-radius`。

单标签行不满足 `eligible_inline_count >= 2`，标签保留真实 LayoutBox，盒级背景仍发 `RoundedRectPrimitive`。关掉 Phase A 能让全部标签回到盒级圆角，但会把多个 inline 重新排成块，不能当产品修复。

## 解决方案

片段背景在单行整盒（含 Phase A orphan）且半径非零时，按 `BorderRadiusSpec::from_style_with_box` 发圆角矩形；椭圆角走既有 path fill。多行 slice 仍按行矩形。盒级路径继续被 `paint_skip` 跳过，避免双绘。回归测试锁定：两个或三个 orphan 标签各一块 3px 圆角且无同色直角 fill；单标签仍一块盒级圆角；无半径 orphan 仍是矩形 fill。
