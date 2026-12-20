---
date: 2026-12-21
modules: layout-engine, style-system, css-sizing
---

# 写面捕获槽后 computed 保留 fallback——布局侧既有臂读 computed 全盲

## 问题描述

stretch() 尺寸槽（刀⑫ 写面 `stretch_func_inner_capture`）把内参原文承载进
`ComputedStyle::stretch_size_slots`，捕获臂 `return true` **不写**对应 computed
字段——`height:stretch(150px)` 的 computed height 保持级联早声明（典型 Auto），
min/max 槽同样保留 fallback。布局侧既有臂按 computed 值判定的全部为此盲判：

- 刀⑭：R695 walk `resolve_sizing_definite_real_length(Auto)=None` → 槽父对子
  % 高 compute-to-auto 塌 0（family block-size×4 红臂）。
- 刀⑮：`fix_abspos_aspect_ratio_auto_sizes` 臂③ 读 `style.min_height`（Auto）
  → min 地板缺席，abspos ar 双 auto 盒塌 0×0；对照探针实证裸
  `min-height:100px` 同塌＝缺口在 computed 读取面而非槽特有。

## 根因分析

写面捕获与布局消费分属两个 pass，中间没有任何「槽值可见性」约定：布局侧
作者天然以为 computed 字段携带有效值。刀⑫ 落地时只接了槽 pass 自己消费，
既有臂的盲区直到对应 WPT 案变红才暴露——且裸值形态（无槽）同塌，单看槽案
会误判为「taffy abspos 不支持 ar」。

## 解决方案

- 布局侧需要槽值时一律走 `stretch_func::resolve_stretch_slot_*` helper（内参
  解析＋margin-box 折算一处口径），不得读 computed 字段替代。
- 新槽接线前先用「裸值对照探针」定界：同构 HTML 把槽形换成裸值形跑一次——
  裸形同塌＝既有臂盲区（修既有臂），裸形过＝槽链断裂（修接线）。刀⑮ 修②
  因对照探针免了一次「给 taffy 补 abspos ar 支持」的错误方向。

## 避免方式

- 给写面捕获类机制（槽、calc 原文承载等）新增字段时，同刀 grep 布局侧该
  字段的全部 computed 读取点，逐点判定是否需要槽 fallback 解析臂。
- 探针三件套：槽形、裸值对照形、相邻 definite 形——三者差分能把病灶定位
  到「读取面 / 接线面 / 传递面」之一，再动代码。
