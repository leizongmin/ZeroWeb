---
date: 2026-12-22
modules: taffy-local,zero-layout-engine
---

# trait impl 方法改名遇同名 trait 默认实现＝静默回退

## 问题描述

刀 k38381 收账 census（732 页池）P2F 42：`grid-self-alignment.html` 单页 −36（全部竖排 item 的 self-start/self-end x/y 偏移互换）、`grid-item-alignment-with-orthogonal-flows.html` −2。这些页面零 baseline 关键字，刀的基线通道门控可证不触发——回归源完全不在刀的功能面。

## 根因分析

为刀新增 accessor 时，把 `impl GridItemStyle for Style` 中 **k38380 已落库的 override** `grid_vertical_writing_mode(_rl)` 改名为 `vertical_writing_mode(_rl)`（与本刀新 trait 方法同名）。而 trait `GridItemStyle` 对旧名保留 default body `false`（k38380 设计，供未接入的 style 类型兜底），消费方 `alignment.rs:269-270`（k38386 的 self-start/end 按 item 书写模式求物理侧）仍调旧名——编译照常通过、无任何告警，Style 的 override 静默落回默认 `false`，全部竖排 item 的 self 对齐按横排解析。

放大因素：`vertical_writing_mode(_rl)` 这两个名字在 HEAD 已被 **另一组 trait**（`FlexboxContainerStyle`/`FlexboxItemStyle`）占用——同名 accessor 跨 trait 重复，取新名前 grep 全仓方法名即可发现冲突，未做。

## 解决方案

1. 撤销改名：`impl GridItemStyle for Style` 与 `&T` 转发 impl 恢复旧名，style/mod.rs、style/grid.rs 相对 HEAD 净零 diff；新调用点改调既有 accessor。
2. 预防：给 trait impl 既有方法改名前，先 grep trait 定义是否有 default body、消费方是否仍调旧名（编译通过≠语义保持）；新增 accessor 命名前 grep 全仓同名方法（跨 trait 冲突也是信号——本例 flex trait 已占名）。
3. 验证面教训：机制刀的页级 census 必须包含与刀「无关」的对齐/书写模式页面（grid-self-alignment 类），门控不触发的页面恰是静默回退的显影剂；单看目标页群 F2P 会漏账。
