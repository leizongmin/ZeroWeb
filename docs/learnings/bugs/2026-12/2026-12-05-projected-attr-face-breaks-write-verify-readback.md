---
date: 2026-12-05
modules: engine
---

# 投影化属性读面泄漏进写核验读回＝静默丢写

## 问题描述

刀k198 把 handle 属性读回调（`shared_state_attr`，服务 `__zw_get_attr_handle`/`__zw_has_attr_handle`）投影化：style 读折叠 `HandleStateIndex.styles`（per-prop 队列投影），页面侧 getAttribute/hasAttribute 因此拿到正确投影值。但编辑引擎 `_zwVaSetStyleProp`（part01d）的写核验读回也走同一回调——投影化后 execCommand 载体 span 的 style 属性整列消失（innerHTML 序列化无 style attr，qV 却能读到值），fs_br/fs-T/fc-T 三钉暴露。

## 根因分析

`_zwVaSetStyleProp` 的写入算法：`style.setProperty` 落内部面 → 读回 attr 权威面核对 → `cur !== valS` 才补 `setAttribute` 合并。该契约（part01d 头注）依赖读回**见不到 pending 投影值**：投影化后读回恰返回刚写入的 pending 值 → `cur==valS` 误判「attr 已落」→ 跳过合并 → 序列化层读物理 attr 为空。投影面本身无错——错在投影与写核验共用了同一个回调，且钉测断言全是负形/计数形，丢写不翻红。

## 解决方案

显式拆面：新增 raw 契约回调 `__zw_get_attr_handle_raw`（attrs-only，语义＝投影化前），写核验读回换面；投影面保留给页面读。避免方式：

1. 给属性面加投影/虚拟视图前，`grep` 枚举底层回调的**全部**调用点并按「页面读／引擎内部写核验」分拣，内部真值消费者单独走 raw 面。
2. 写后序列化路径（write → verify → serialize）要有正向钉测（写完断言序列化含声明），负形断言抓不住丢写。
