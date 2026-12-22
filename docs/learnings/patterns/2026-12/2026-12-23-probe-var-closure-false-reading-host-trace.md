---
date: 2026-12-23
modules: engine,webview
---

# 探针断言读变量绑定层可能假读：host trace 多层交叉定谳

## 问题描述

WPT scripthash 探针页用闭包内 `var hashRan` ＋ hash script 里 `window.zwHashRan()` 回写做执行标记，markers 断言恒读 `HASHRAN:false`，据此误判「hash script 被静默拦截」。实际 host trace 显示该 script `blocked=false` 且完整执行（`FN:function` 在）——标记链在**变量绑定层**断裂，不在执行层。

## 根因分析

非严格模式下闭包捕获的 `var hashRan` 与 `window.zwHashRan` 属性是两条绑定：探针 markers 闭包读的是自身作用域 var，hash script 写的是 window 属性，互不可见。单点断言（只读一个绑定）把「绑定没接上」读成「代码没执行」；此前还发生过纯静态推理三假设连续被证伪的空转——缺的是执行层直接证据。

## 解决方案

标记断言只作一面，定谳靠多层交叉：①runner 侧开 `ZW_SHAPED_ADVANCE_TRACE=1`（make 前置 env 透传，main 里 `tracing_subscriber::fmt().init()`）＋临时 `tracing::info!` 记 blocked/full_len 等执行面事实，跑完即撤；②函数存在性（`typeof window.x === 'function'`）作第二面；③探针页标记统一走 window 属性（`window.zwHashRan = true`），避免 var 闭包绑定分裂。凡「断言读数」与「行为预期」矛盾时，先怀疑读数通道（变量绑定/事件序/runner 改写保真），再动实现；纯静态推理不超过一轮就该转向执行面取证。
