---
date: 2026-11-30
modules: zero-style-system
---

# 注册面外 CSS 属性的继承接线三点

## 问题描述

`interpolate-size`（css-values-5）在此前刀位刻意未入 `PropertyRegistry::known_properties()` 注册面——apply/gCS/validate 通道直连 `ComputedStyle` 槽（G1a 刀边界）。后续刀位（k182）需要其继承语义（`:root { interpolate-size: allow-keywords }` 后代生效）时发现：仅把它加进 `is_inherited()` 白名单**不产生任何效果**。

## 根因分析

隐式继承填充循环（`style-system/src/inheritance.rs` `compute_inherited_style_with_quirks`）按 `known_properties()` 迭代，再对每个未级联且 `is_inherited()` 的属性调 `inherit_property()`。三点缺一即静默无操作：

1. 属性不在 `known_properties()` → 循环根本看不到它；
2. `is_inherited()` 无条目 → `unset`/`revert` 关键字按非继承回落 initial（且关键帧 unset 解析 `animation.rs` 同表消费）；
3. `inherit_property()` 无臂 → 返回 false＝no-op，子槽保持 `ComputedStyle::default()` 初值——级联胜者被主循环 apply 臂覆盖所以显式声明正常，唯独继承链断。

即便三点齐备（进注册面），填充循环仍不可达——除非同时把属性加进 `known_properties()`，而那会连带 CSS.supports 门、`test_apply_initial_value_all_properties` 完整性合同（每个 known 属性必须有 `apply_initial_value` 臂）与注册面初值枚举臂。

## 解决方案

最小接线 = 三点定制、不进注册面：

- `inheritance.rs`：填充循环后补 bespoke 块——`!cascaded.contains_key(prop) && parent.is_some()` 时拷父槽值（color-scheme 预解析块同型先例）；
- `inherit.rs`：`inherit_property` 补显式 `inherit`/`unset` 关键字臂；
- `registry.rs`：`is_inherited()` 补条目（服务 unset/revert/关键帧解析，与隐式继承无关但语义同源）。

判据：属性已具备 apply/gCS/validate 独立通道而只缺继承语义时，走此三点；若还需要 CSS.supports 或 initial 完整性合同，才考虑全注册面接入（kc5r92 math-depth/kc5r94 font-palette 先例，三表齐注）。新增继承属性时先 grep 该属性是否在 `known_properties()`，在注册面外就按三点接线，不要只加 `is_inherited()` 以为完事。
