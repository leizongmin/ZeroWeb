---
date: 2026-12-03
modules: zero-engine
---

# shim 装载窗宿主缺席 × 新增缓存机器＝伪真值钉死（r155 template/LABEL 两钉回归）

## 问题描述

刀127（273f2b7c6）为 tag 快查新增 `_zwTagSeenFast` dict（miss 落 `_realTag` 全链后全量存档），落地后 `test_template_clone_checkbox_activation_r155` 与 `test_label_span_click_forward_r155` 整链红：`#tpl` 的 tagName 恒 `'DIV'`、`template.content` 落 string 臂（elems:0）、LABEL 转发断。而宿主侧全对（`__zw_get_tag('#tpl')`＝'template'、`__zw_query_all_tagged('*')` payload 正确）、zero-dom 三探针全绿、绿树（d5bb9076f）同钉绿。

## 根因分析

两个**计算窗**分裂，诊断用同一条日志里的双探针定谳（`hastag=` 裸标识符 typeof ＋ `ghastag=` globalThis 属性 typeof）：

1. **装载窗**：bridge 测试惯序是 `sandbox.execute(generate_js_dom_shim())` 先于 `register_dom_callbacks`（200+ 测试文件）。宿主回调挂载发生在每次 `execute` 开头（v8_runtime `execute_with_catch` 挂当时已注册的全表面）——shim 装载/首建窗全局**没有**宿主回调。此窗内对 `'#tpl'` 的 tag 首算走 `_tagFromSel` 启发式（id-only 恒 DIV），被 `_zwTagSeenFast` **存档**。
2. **注册序无事件**：`register_dom_callbacks` 纯 Rust、无 apply 无 drain——epoch 指纹（apply 代际＋pending 数组身份/长度＋`_zwPAGen`）不翻，`_zwP39EpochSync` 不清章。
3. **测试窗**：全局已挂载（宿主臂可用），但缓存命中直接返 DIV；除非 apply 翻章，毒值存活到期末。

判读时的三个反直觉陷阱：
- `typeof __zw_get_tag` 在闭包内 undefined 而测试脚本全局可直调——不是遮蔽（全 shim 无 var/形参位声明、无 with），是**同一 Context 不同时刻**；`ghastag=function` 才是遮蔽信号。
- 缓存写入只发生在 miss 首，日志值＝首算时刻的状态快照——「注册后为什么还读到 undefined」的答案是「注册后根本没重算」。
- `STAGE:host:head@head`（另一 sel 的宿主臂命中）与 `HOSTLOG:never`（#tpl 宿主臂从未运行）并存＝两窗分裂的直接证据。

## 解决方案

存档门：`_zwTagFast` 只在 `typeof __zw_get_tag === 'function'` 时写 `_zwTagSeenFast`（a34c99238）。挂载是 execute 开头对全注册面一次性挂，单门即判回调面在场；生产序（register 先于 shim）恒真、缓存语义零变化；宿主在场但 miss 的 DIV 兜底窗仍由 epoch 翻转服务。自愈：注册后首读 miss → 宿主臂真算 → 正确值入缓存。

## 避免方式

给 shim 新增任何「首算后存档」型缓存时，先问：**装载窗（宿主回调缺席）首算的值会不会被钉死？注册/挂载这类纯 Rust 序翻不翻章？** 会钉死就必须加「宿主在场」门或不缓存启发式兜底值。同族风险面：`_zwSelNsCache`/`_zwTagCache`（payload 灌注型，宿主缺席时拿不到 payload 天然无毒）、`_zwP39TagSeen`/`_zwP39HandleSeen`（只由宿主臂/表臂写入，无毒）。

## 排查套路沉淀

分层证伪序：宿主直调（`execute_script` 探针）→ shim 层 per-key 日志 dict（防 SEQ 枚举覆盖只捕末次）→ 双 typeof 探针（裸标识符 vs globalThis 前缀）判遮蔽 vs 缺席 → boot 标记判计算窗。混合树归因（绿树逐文件覆盖红树）在「毒=机制交互」时判别力有限（本例单文件覆盖腿永远不绿，因为毒是缓存机器与 harness 惯序的乘积），先做作用域/时序判别再上混合树。
