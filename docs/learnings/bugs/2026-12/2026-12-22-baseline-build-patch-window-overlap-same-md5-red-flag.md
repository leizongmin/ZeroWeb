---
date: 2026-12-22
modules: tests/wpt-runner, tooling
---

# 基线构建与补丁写入窗重叠＝A/B bin 同 md5 污染基线

## 问题描述

k495c 探针轮为验证「品牌补丁零行为差」做 A/B 双臂 solo：A 臂＝干净 HEAD 基线 bin，B 臂＝补丁 bin。两 bin md5 逐位相同（`4d6b707c`）。「源变了 bin 却同 md5」本应是即时红旗，但初判时被解读为「补丁是 no-op」的直接证据，差点把污染基线当成对照臂。

## 根因分析

品牌补丁写入探针 worktree 的时刻（00:16:33 mtime）与 baseline cargo build 的编译窗重叠：cargo 按文件 mtime 增量编译，读到的已是含补丁的源。于是「基线 bin」从编译起就含补丁，A/B 两 bin 同源同字节。

这类污染的隐蔽性在于：补丁零行为差的结论**恰好仍成立**（两臂都含补丁→差分为零），但证据链无效——真正干净基线（armA 重建后 `9f6ca52f`）与补丁臂（`3bafcb2b`）md5 不同才是有效对照。结论碰巧正确不等于流程正确；若补丁真有行为差，污染基线会把行为差判成零。

## 解决方案

- 「源变更应改变 bin 时，PRE/POST md5 必须期望不同；同 md5 ＝ 即时红旗」（no-op 变更或 build/patch race），先查写入 mtime 与编译窗重叠再下结论。
- 双臂对照的基线 bin 必须在补丁写入**之前**冻结（或补丁写入后回退源码重建），并在电池/腿级门里锚定双臂 md5 期望值不同。
- 相关先例：`chain-build-stale-bin-freeze-loophole`（cargo 断链后 cp 陈旧 bin＝假冻结）同属「bin 身份与源态脱钩」族。
