---
date: 2026-12-08
modules: zero-engine, zero-webview
---

# 宿主倒置表非空化激活既有 gated 臂——出版点过滤优于逐消费面 gate

## 问题描述

刀233 身份通道落码（BindHandleToSel wire＋收养绑定）后全量腿净 -52。收养把静态元素 selector 写进宿主倒置表 `selector_handle_map`，使 shim 中多处「倒置表为空则早退」的既有 gate（如 `_zwUpgradeTagEnumIdentity` 的 `!_hiMap.size` 早退）首次对静态页激活，暴露出各消费面从未被静态页覆盖过的路径，回归成簇（nameditem gEBT 丢元素、r145 派发键域劫持致页面事件静默丢失等）。

## 根因分析

1. 新数据源（收养绑定）进入共享倒置表时，只核查了新增消费面，未核查「以表空为条件」的既有 gated 臂——表非空化本身改变语义。
2. 反查视图（sel→handle）的收养条目泄漏进 JS 可见面后，7 处反查消费面中仅 2 处有 gate，逐消费面补 gate 既易漏也无法穷举。

## 解决方案

- 新增任何数据源进共享表前，全量 grep 消费面，特别是以空/非空为分支条件的既有 gate。
- 泄漏类问题修在出版点（表唯一写入点 `merge_handle_selectors` 过滤收养绑定，只进正置表不进 JS 反查视图），而非逐消费面 gate：写入点唯一、消费面开放集，出版点过滤覆盖全部现在与未来的读者。
- 判别手段：单点禁用注册波各层（注册→上报→fresh→sticky→派发键域，见 [[2026-12-08-single-point-disable-bisection]]）定位具体泄漏面。
