---
date: 2026-12-26
modules: engine
---

# plain 世界 inline handler 双执行：直执臂与派发站 getter 回落缺互斥，事件对象章门收口

## 问题描述

WPT `Event-dispatch-single-activation-behavior` 33 条失败全部为
`assert_array_equals: lengths differ, expected 1, got 2`：同一元素的 activation
数组被 push 两次，而 input 事件本身只派发一次。页面机制是
`template.content` 克隆子树上 `.click()`——即 `_zwMEl` plain 世界（无 sel/handle
陷阱的 mock 节点）。

## 根因分析

plain 世界的 inline on\* 内容属性 handler 有**两个执行面**，缺互斥：

1. **直执臂**：`_zwMElClick`（`part03.js`）的 R152（onclick）与 R155
   （`_r155Inl`，input/change）在激活前后直接编译执行属性体；
2. **派发站臂**：`_zwMElDispatchEvent` 的 fireStation 在 target 站先跑 s186 臂
   （`node['on'+t]`），刀115 在 `HTMLElement.prototype` 上给 on\* 装的
   getter 会对**未设槽位的节点做内容属性回落编译**并返回 fn——于是刚被
   `_r155Inl` 直执过的同一段属性体在派发站再执行一次。

刀115 getter 有一条 `ownerDocument === globalThis.document` 恒等门，导致双执行
**只在高分之一暴露**：克隆件嵌在 plain 父下时 ownerDocument 恒等命中 → getter
回落 → 双发；直接挂在 proxy 父（test_container）下时门 miss → 恰单发。平铺
形态的历史绿账把该缺口埋了多个刀次。R519 臂（属性编译消费）确实排除了
click/input/change 三型，注释写明「三型由 `_zwMElClick` 特判面拥有」——但
s186 臂在 if 链**先判**，排除注释管不到它。

帧工厂元素（part05）`dispatchEvent` 是 generic EventTarget 臂（只读
`_et_listeners`，无 inline 面），它们**依赖**直执臂——所以不能删直执，只能
让派发站让位。

## 解决方案

不删任何一臂，给**事件对象**打章（`__zwK558InlDone`）：

- `_r155Inl` 返回「已直执」布尔；input/change 派发事件与 R152 直执后的 click
  事件在 dispatch 前打章；
- fireStation 的 s186/R519 双臂统一章门：章在即整体跳过。

关键设计点：章打在点击链产出的**三事件对象**上而非节点上——节点标记会误杀
页面后续手派同型事件（每个 dispatch 都应触发 inline handler），事件对象标记
天然限定单次派发；且 generic ET 臂不消费该章，帧工厂路径行为零变化。

## 避免方式

- 多世界 shim 里同一语义（inline handler 执行）出现在多个执行面时，新增执行面
  必须审计全部既有面的互斥声明——排除注释只覆盖它所在的分支。
- 「A 形态单发、B 形态双发」类分形 bug，第一探针就该带分形维度（父节点类型、
  ownerDocument 恒等、挂载位置），单形态全绿会假阴性。
- 双执行定位用 `new Error().stack` 堆栈探针一次拿到全部调用点，比逐臂读代码
  快且不留猜测。
