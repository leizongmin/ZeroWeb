---
date: 2026-12-10
modules: engine
---

# 引擎桥测 per-step-pristine apply 模型必须步间重播种 shim 视图——k261 起 wire 章重算前提由渲染器 apply 通知承载

## 问题

刀k261（CE 外摘挂 wire 章发射前重算 `_zwK261FreshSelWire`）落地后，桥测
`test_html_table_delete_row_and_section_r3243` Pass→Fail：② `deleteRow(-1)`
的 victim 选择正确（`.rows` stale 窗末位＝r1），发射的 Remove wire 却是
`tr:nth-child(1)`——对 pristine 基错摘 r0。失败形态像「k261 重算算错位次」，
实际是测试模型与 shim 状态失配。

## 根因

引擎桥测的通用约定是 **per-step-pristine apply**：每步把该步 mutations 重放到
pristine 快照（`apply_mutations_to_html_with_handles(initial, batch)`）。而 shim
的摘挂 wire 自 k261 起取「发射时点 JS 融合视图」元素序，其前提（helper 头注明
言）是「journal 按发射序 apply，第 i 条 apply 时树态 == 第 i 条发射时融合视图」。
该前提在真实渲染器由一条**不变式**承载：journal drain ⇒ apply ⇒ 必发
`__zw_apply_generation_bump`（webview R379／renderer page_scripts slice33 RP-3
通知点）→ R3254-E2 整表作废 `_zwPendingRemoved`，融合视图与树态天然一致。

测试若在步间只 `mutations.clear()`＋`bump_mut_drain_gen()`（模拟 drain）而**不发
shim 通知**，且 apply 基保持 pristine，就造出真实系统不可达的状态：journal 已清、
pending 窗未关——融合视图仍剔除前步已删兄弟（R310 同桶过滤），重算位次相对
pristine 基前移，wire 错位。victim 选择经 `.rows` 跨容器 stale 窗不受影响，
故失败只显形在 wire 位次上。

## 解决

步间调 `__zw_reset_pending_state()`（R5266 换代挂钩）使 shim 视图与 apply 基
重对齐——融合视图 == pristine 基，重算位次与缓章一致。r3243 同测 ③④⑤ 本就
用此挂钩做场景隔离，①② 间补上即完成约定闭环；k261 三站点（R125 removeChild／
appendChild move-in／自摘 remove）同一前提，凡步间清 journal 的桥测一律适用。

**不选 shim 侧探针加固**（发射前对父 pending 兄弟做 host 在场探测择位）：虽可
兼容两模型，但给 remove 路径加桥往返，且探测误判会重新引入 k261 所修的真实页
popover-focus P8/P9 永久树损坏。模型缺口在测试侧补齐零 shim 风险。

## 判别与避免

- 新写/改动涉结构 mutation 的引擎桥测时，步间若清 journal 且 apply 基不携带前步
  mutation，必须步间 `__zw_reset_pending_state()`（或发 apply 通知模拟串）；
  只 bump drain 代际不够——它只服务增量视图链，不关 shim pending 窗。
- 「wire 发射后摘错相邻兄弟」且 victim 选择正确的失败形，先查测试模型步间
  shim 状态与 apply 基是否一致，再查重算逻辑本身。
- 判别锚点：`bump_mut_drain_gen`（host 侧 MUT_DRAIN_GEN）只作废宿主视图缓存键；
  shim pending 窗的关闭通道是 `__zw_apply_generation_bump`（R3254-E2）或
  `__zw_reset_pending_state`（R5266 换代）——三者语义不同，模拟 drain ≠ 模拟 apply。
