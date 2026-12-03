---
date: 2026-12-03
modules: zero-engine
---

# 共享 realm 原型成员挂载必须 receiver-keyed，闭包捕获即 misroute

## 问题描述

worker 五族接口的成员挂载（k132/k133 在 wctx own、k134 迁 WorkerGlobalScope.prototype）运行在共享 realm：所有 worker 构造共用同一个 prototype 对象。k134 首版把成员闭包捕获「mount 时那个 worker 的 main/wctx/实例」，englib 嵌套 worker 测试当场 1 新红（中继结果恒 pending），且 runner 探针石锤了更广的破坏面：worker c1 脚本 `self.myTag='c1'` 后回调里 bare `self.myTag` 取到的是**后建的 worker d1 的标记**——同页先后多 worker 时，老 worker 一切 bare `self`/定时器/错误槽读取全部被劫持到最新构造者的 wctx。

## 根因分析

老 worker 的回调函数作用域链含 `with(它自己的 wctx)`。bare `self` 解析：own 已删（must inherit 断言要求）→ 原型链 → `WorkerGlobalScope.prototype.self` getter → getter 返回**闭包捕获的 wctx**＝最后一次挂载（最后一个构造的 worker）的实例。单 worker 页永不触发（最新构造者就是自己），探针全绿——破坏只在嵌套/先后多 worker 页显形，全量腿 A/B 的 mover 也只有 worker idl 一页能看见。闭包捕获形的一切状态（location 实例、定时器序号、错误槽、importScripts base）共享同一 misroute 窗；二分同时证明症状与影子前导链聚合无关（回退 own-only 仍红）。

## 解决方案

原型成员状态一律 receiver-keyed，闭包值只兜底：

- 挂载时在 wctx 上落非枚举隐藏槽（`_k134Loc/_k134Nav/_k134Org/_k134Main/_k134Imp/_k134H`；`_k134*` 槽名不与 idl 成员名冲突，idlharness 只按成员清单断 own，额外 own 名无害）；
- 每个成员 getter/setter/op 先品牌门（`this` 必须是实例，{} 恒抛），再 `_k134Recv(this)`（按 `t._k134Main` 存在性判接收者）取 per-wctx 状态，取不到（undefined/null/globalThis 装箱 this 形）才回落闭包捕获值；
- `self` getter 直接 `return this`；定时器字符串形态的 `with(self)` 编译体 `.call()` 目标同样改传接收者 wctx。

判据：在共享对象（原型、跨实例注册表、单例 host 对象）上挂带 per-instance 状态的成员时，状态必须能从 `this` 解析——挂载闭包捕获的实例只对「挂载那一刻的实例」正确。V8 `with` 查链按 spec 走原型链且 receiver＝with 对象，bare 读经原型 getter 天然拿到正确 `this`，不需要把原型名搬进 var 遮蔽层。同类风险面：k132 Worker.prototype 共享复用（R3089 族）、未来 MessagePort/BroadcastChannel 通道族挂载。
