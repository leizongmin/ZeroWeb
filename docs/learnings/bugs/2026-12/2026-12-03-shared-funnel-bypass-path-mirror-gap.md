---
date: 2026-12-03
modules: js_dom_shim, js_dom_bridge_tests
---

# 共享漏斗修复后必须普查不经漏斗的回落路径（镜像缺口三连实证）

## 问题描述

`document` 面查询的 removed 节点 stale 观测：s45/s46/s47 三钉红。漏斗
`_zwHitPendingRemoved`（part05.js）与记账两侧经仪器探针全部证明正确工作
（`FN[in=#mv46 p1=1]`×3＝host 命中与全查列重扫候选均被正确滤掉），但红值仍在。
刀127.3 修掉 QSA 臂的 R161 pending 合并复活（`_zwPRSet().has()` 身份剔除）后
after_qsa 翻绿，after_qs 仍红；刀127.4 才定位到 qS 面的 R145 per-tag 索引臂与
深层扫臂把同一 removed 条目不经漏斗直接返回。

## 根因分析

查询消费面是多入口扇形：共享漏斗只守在「host 命中＋全查列重扫」两条路径上，
host miss 后的各 pending 回落臂（R145 tag 索引、深层扫、R161 QSA 合并、
`_zwPendingAddedById` 直查、gEBI 镜像）各自独立访问同一 pending 注册表，其中
任何一个缺 removed 剔除守卫都会复活同一红值。修共享机制的「一个面」后，其余
消费入口的同构缺陷成为镜像缺口——三钉红面上看是三处独立 bug，根因却是同一
注册表在多个回落臂缺失同一道门。

伴随陷阱：**批语境红面掩盖**。全量批（并行线程上下文）里 s46 只显示 after_qsa
红、after_qs 绿；solo 跑才是双面红。若按批语境归因会得出「qS 面无缺陷」的假阴，
漏掉 R145。判读以 solo 为权威语境（同 battery-vs-solo 先例），批/solo 形态分裂
本身要作为归因线索而非结论。

## 解决方案

- 修共享机制的单面后，对同一注册表/机制的全部消费入口做**普查**再收口：本例
  R161（QSA 合并）→ R145 索引臂＋deep 扫 → `_zwPendingAddedById` 直查臂与
  gEBI 面（无红驱动不扩刀，但须挂账）。
- 同门修法保持一致：`typeof _zwPRSet === 'function' && _zwPRSet().has(候选)`
  身份直查（removed 与 pending-added 语义互斥，O(1)；memo 生命周期由 E2 清表
  点同步作废保证，刀127.3 时已核对两处清表点）。
- 仪器探针直接嵌入漏斗入口记录全部调用（in 串＋相 1 结果），经钉 assert 消息
  带出——「漏斗全对而红仍在」即指向不经漏斗的旁路，比逐臂猜测定位快一个量级。
