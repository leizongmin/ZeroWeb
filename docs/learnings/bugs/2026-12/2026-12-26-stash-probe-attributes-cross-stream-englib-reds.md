---
date: 2026-12-26
modules: engine, testing
---

# rebase 后 englib 新红：stash 单刀面探针对 pristine HEAD 复跑，把「本刀引入」与「树内容带入」分开归因

## 问题描述

刀k559（shim 单文件 JS 改动）的 englib 门跑出 130F，比 k558 基线 117F 多 14 个
红。红集（xpath/named-access/form-owner/range-direction/title-writeback 等）与
本刀零交集，但无法凭主题直觉写进记账——若不实证归因，提交要么被误判引入回归
而阻塞，要么把别人流的红记成自己的净效。

## 根因分析

k558 的 englib 证据取自 rebase 前的树（k557 基座）；k559 开工时 `git pull
--rebase` 把兄弟流的提交（cssom getComputedStyle、scroll-animations、paint
mix-blend 及合并）一并带入。 englib 失败集是**树态函数**而非「上轮文档数字」：
比对基线（117F）对应的树已不存在，14 个新红到底来自 rebase 内容还是本刀，
文档数字无法回答。

## 解决方案

**stash 本刀改动 → pristine HEAD 上复跑嫌疑红 → pop 恢复**：

1. `git stash push <本刀文件>` 后按红名定向复跑
   （`cargo test -p zero-engine --lib -- <test_name>`，test-guard 包裹）；
2. 嫌疑红在 pristine HEAD 上**仍红** ⇒ 树内容带入（属主流 bisect 归因），
   **变绿** ⇒ 本刀引入；
3. 反向核净效：把上轮绿、本轮红的 Pi 项也在 pristine 复跑，红 ⇒ 本刀复活。

刀k559 实测：14 项嫌疑红 5+9 全红于 pristine（零本刀责任），
`test_pi_attribute_layer_r123` 红于 pristine（＝本刀真净效）。
二进制已编译后定向复跑秒级返回，总开销约 15 分钟（两次全量编译内）。

## 避免方式

- englib 门禁比对永远用**开工 HEAD 实测失败集**（k123 已记），且 rebase 带入
  兄弟流提交后，基线漂移会伪装成「本刀新红」——先归因再记账。
- 单刀面 stash 探针是最低成本的责任切分手段：同一棵树、同一份编译、只差本刀
  改动，结论不需要 bisect 整段历史。
- 断言红 ≠ 运行时破面：复跑前先查 runner 全量腿是否同形失败（刀k559 腿侧
  Fail=52−12 精确、无同形破面），可提前排除大范围 shim 破坏类假设。
