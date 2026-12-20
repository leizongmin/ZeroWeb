---
date: 2026-12-18
modules: wpt-runner, testing
---

# 新建 git worktree 跑 wpt-runner 必须整树同步 gitignored 支撑件

## 问题

隔离 worktree checkout 后跑 wpt-runner 语料腿，全部页面 0 Pass 且报「load testharness.js」失败，表现为整带 bad——实为探针 VOID（环境失效），与被测代码行为无关。

## 根因

`tests/wpt-runner/wpt-data/` 下 gitignored 语料不随 `git worktree add` 复制。缺 `resources/`（testharness.js）时全页加载失败；后续又暴露 `common/` 缺失（subsetTest is not defined）、`css/support/` 与 editing 语料残缺等层层补不完的形态。零字节/零 Pass 输出与代码回归同形，直接误判。

## 解决方案

新建 worktree 后立即从主 clone 整树同步支撑件（`rsync -a` 全量 `wpt-data/`，约 500MB，含 resources/common/css/support/editing），再跑任何腿；不要按报错逐目录补拷。判读前用单页健康页 spot（Pass>0）验证环境有效，0 Pass 带先疑环境后疑代码。注意 /tmp 常为 tmpfs：worktree 自带 target 目录在大仓可写满盘（建前 `df` 核对、腿间清理）。
