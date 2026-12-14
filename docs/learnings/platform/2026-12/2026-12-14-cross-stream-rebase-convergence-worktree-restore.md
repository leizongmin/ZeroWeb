---
date: 2026-12-14
modules: tooling
---

# 跨流 rebase 后本地 clone 收敛：mixed reset 的假删除形与显式路径恢复

## 问题描述

双独立 clone 并行流（k381 dom 流 + k378 css 流同 origin/main）下，本 clone 落后且未含他流已推提交（他流新增文件本 clone 磁盘上不存在）。用 `git reset origin/main`（mixed）把本地 HEAD/index 对齐远端 tip 后，`git status` 出现大量 `D`（deleted）与 `M`：他流新增的文件（如 `crates/engine/src/js_dom_bridge_tests/part251_*.rs`、`docs/compat/wptfyi/coverage-*.json`）index 说有、磁盘没有 → 假删除形；他流修改过的共享文档磁盘是旧版 → 假修改形。工作树与 HEAD 不一致，状态域被污染。

## 根因分析

mixed reset 只移动 HEAD 与 index，**不创建/更新工作文件**。它假设工作树对「HEAD 移动前后都未变的文件」已经与旧 HEAD 一致——当本地 HEAD 基线落后、他流 push 引入了本 clone 从未 checkout 过的新文件时，该假设不成立。rebase 会 checkout 出新文件所以没这个问题；reset 不会。

## 解决方案

收敛序列（孪生/并行流安全路径）：

1. 重放与推送用 **temp worktree**（`git worktree add /tmp/<name> origin/main` + `cherry-pick` 本地链），与主工作树隔离；同 patch 异 hash 的兄弟链抢先 push 时，`git diff <my-tip> origin/main` 为空即树恒等，让位认其落地，不重复 push。
2. 主 clone 收敛用 `git reset origin/main`（mixed）后，**必须**对全部 `D`/`M` 状态的他流文件执行 `git checkout -- <显式路径列表>`（从 index 恢复磁盘）。
3. **禁止 `git checkout -- .` / `git restore .`**：会把他流/兄弟席的 unstaged WIP（如本例 part03/part15 的在飞刀体）一并碾回 HEAD。
4. 收敛后核对：`git status` 应只剩兄弟席 WIP 与 untracked；`git diff --stat HEAD -- <本流刀体文件>` 确认已入库面为净。

（2026-12-14 刀k381 收口实例：origin/main 9acd5ee5d；8 路径显式恢复后状态域还原为仅 k380b WIP。）
