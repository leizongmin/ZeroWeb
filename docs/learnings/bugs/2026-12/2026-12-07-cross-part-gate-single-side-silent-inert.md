---
date: 2026-12-07
modules: engine
---

# 跨 part 协议状态（哨/旗标/门）单端落地＝静默失效，solo 全绿而电池显形

## 问题描述

刀k246 电池 wc 腿暴露 `custom-elements/reactions/Document.html` T3 新红（`adoptNode on Document must enqueue an adopted reaction…` 断言 `got ["adopted","adopted"] length 2`）。刀面为去重 adopted 双派发引入全局哨 `_zwAdoptDelegateGate`：part06 读端（R2818 hook 门读哨）与 part03 写端（k212 委托 face 转发窗置位）是同一协议的两端，但冻结的判读 bin（armB，`64c822f2`）字节 grep 哨串 **0 命中**——协议两端都没进 bin；返工迭代中还出现过中间产物（b2 bin，12:12Z）两端仍 0 命中的形态。失效形态恰是「solo 全绿、电池显形」：solo 判读面（目标两页＋triage 名单）没有覆盖 k212 detached/查询域 adoptNode 委托路径，只有整语料电池腿会走到。

## 根因分析

1. **协议状态分散在两个 part 文件**：shim 是 34-part 拼接体（非独立作用域），跨 part 的哨/旗标/门协议两端没有同刀原子落地机制——一轮编辑只落了读端，写端在后续迭代才补齐。
2. **bin 冻结与刀面演化竞争**：电池 bin 在发射前冻结，刀面修复在电池在飞期继续演进——判读域（frozen bin）与工作树/提交面静默漂移，bin 里到底嵌了协议的哪一端只能靠字节取证。
3. **solo 判读面盲区**：triage 名单按「定义域亲戚页」列选时漏了走委托路径的语料页（reactions/Document.html），单端失效在 solo 域不可观测。

## 解决方案

- 协议配对补全：part03 写端置位（`globalThis._zwAdoptDelegateGate = true` 预派发前，`try/finally` 复位防 R2818 抛 Document 节点错残留哨抑制后续直调）＋part06 读端门条件；直调面不设哨零扰动。
- **冻结 bin 双向字节 grep**：验收冻结产物时必须对协议两端各自的关键串分别 grep（本例哨串共 4 处、其中写端置位串恰 1 处＝双端齐），0 命中或单端命中的中间 bin 弃用。
- **收账双段记账**：电池判读域暴露的 REG 不与刀体混记——刀体按判读 bin（armB）记账，REG 返工单独构建 armC 复验（对 pre-knife armA 全域 F/T diff 收口到恰目标增益页）后另段记账，不把未判读字节记成已验证。
- triage 名单按「改动派发面可达的全部语料路径」补全：改动 adopt/conn 派发面时，凡走 detached/查询域委托 face 的页都在爆面上。
