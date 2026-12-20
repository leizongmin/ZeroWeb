---
date: 2026-12-08
modules: zero-engine
---

# worktree 构建 rusty_v8 需环境变量指向 archive 文件绝对路径

## 问题描述

在 `/tmp` 下建 HEAD worktree 跑 englib 基线实测时，`zero-engine` 构建两次失败：先是 rusty_v8 archive NotFound，复制 `librusty_v8.a` 进 worktree 后仍 IsADirectory。

## 根因分析

- `.cargo/rusty_v8/archive` 是 gitignored 二进制缓存，不随 worktree 带出；
- 根 `Cargo.toml` 的 `[env] RUSTY_V8_ARCHIVE` 用相对路径，worktree cwd 下失效；
- build.rs 把 `RUSTY_V8_ARCHIVE` 当**文件**路径（非目录）——把 archive 当目录复制进去反而报 IsADirectory。

## 解决方案

构建命令显式带环境变量，指向 archive **文件**的绝对路径（主仓缓存内）：

```sh
RUSTY_V8_ARCHIVE=$PWD/target/debug/build/gn_out/obj/librusty_v8.a cargo build -p zero-engine
```

要点：cargo 的 `[env]` 节不覆盖已设环境变量，命令行前缀可稳定绕过；建基线 worktree 时应预判 gitignored 二进制缓存不跟随，别等 NotFound 再排查。
