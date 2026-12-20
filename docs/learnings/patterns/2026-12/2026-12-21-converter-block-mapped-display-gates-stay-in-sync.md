---
date: 2026-12-21
modules: layout-engine
---

# converter 映射 taffy Block 的 display 值必须与按 DisplayValue 分域的 pass gate 同步

## 问题描述

`apply_intrinsic_content_sizing`（engine/sizing.rs 3.1 固有宽 pass）的 block gate
只认 `DisplayValue::Block | ListItem`，而 converter/mod.rs `convert_display` 把
`FlowRoot`（连同 Flow/Inline/InlineBlock 等）一并映射 `taffy Display::Block`、
`width:max-content` 映射 `length(0)`。flow-root 容器于是过不了 gate：无人测量
固有宽，`length(0)` 原样落地——任何 `display:flow-root; width:max-content` 页
容器塌 0（stretch-function-replaced-contribution-001 残红根因；无 stretch 的
通用面探针 0×50 复现）。

这不是首例：ListItem 同款塌 0 早有判例（t-fup-s24-flip-red，gate 补 ListItem）。
两个值分两轮各自补齐，说明该缺口是结构性的。

## 根因分析

converter 是「display → taffy 布局行为」的投影层，把多个 DisplayValue 压到同
一 taffy 目标；而布局 pass 的预筛 gate 按原始 `DisplayValue` 枚举逐值列名。两
处清单没有单一事实源：converter 加映射或新增 display 值时，没有机制提醒同步
每个按 display 分域的 gate。缺位的后果是静默塌 0 或静默跳过，只有带该形态的
WPT 案翻红才显形。

## 解决方案

- gate 写 `matches!(s.display, ...)` 逐值清单时，对照 `convert_display` 的映射
  表补全「映射到同一 taffy 目标」的全部值（本修补 FlowRoot，css-display-3
  §flow-root 块容器语义）。
- 新增/改动 converter display 映射的同一提交内，grep 全部
  `matches!(s.display` / `matches!(style.display` 分域点逐点核对（sizing、
  intrinsic_sizing、tree、converter 自身）。
- 探针定界用「无目标特性通用面」：先测 `flow-root + max-content + 定宽块子`
  （无 stretch）再测特性面——通用面塌 0 即 gate/映射缺口，特性面才坏才是特
  性链问题（rk516 e5/e6 对照实证，避免在槽链里空转）。

## 避免方式

- 长期解是把「哪些 DisplayValue 按 block 容器参与固有 sizing」提为单一谓词
  函数，converter 与 pass gate 共用；在第二个实例出现时（本例）即是提取时机。
- 新 display 关键字落地 checklist 加一项：converter 映射表 + 各 pass display
  gate 双清单核对。
