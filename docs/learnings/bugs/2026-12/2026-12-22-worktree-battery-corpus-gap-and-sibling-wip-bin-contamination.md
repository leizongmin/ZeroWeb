---
date: 2026-12-22
modules: wpt-runner, engineering-process
---

# 隔离环境归因双伪影——worktree 语料缺口假红与共享树快照 bin 烘焙他席在飞 WIP

## 问题描述

同一刀面（part15 单 hunk）的归因过程中连续踩中两个环境伪影，把「无辜
hunk」先后误判为「净 HEAD 也红」（→落库世代漂移论）和「他席 WIP 污染」，
消耗多轮 build×page 循环：

1. **worktree 语料缺口假红**：`git worktree` 只带出 tracked 文件；
   `tests/wpt-runner/wpt-data` 的 resources/ 与大部分测试体是 fetch 脚本
   产物（untracked），worktree 中缺失。单页腿输出
   `Fail <page> :: load testharness.js / No such file or directory`
   （172 字节）——F=2 的计数与真实回归脸无法从行数区分。
2. **共享树快照 bin 烘焙他席 WIP**：主树 `cargo build` 的 bin 恒等于
   「构建时刻工作树全部内容」。他席（k510）在飞编辑（part02/03/06）被
   顺带烘焙进本席 solo bin 77adc102；他席的半成品刀面引入的
   XMLSerializer 前缀脸被 face-diff 归因到本席 hunk。该脸在他席完整落库
   （909c4a76f）后自愈——伪影生命周期短于排查周期。

## 根因

- **伪影 1**：run 的域枚举能走通（目录名 tracked）但资源加载失败，失败形
  （F 计数）与真回归同形；且该假红发生在「修复 bin」与「基线 bin」构建
  环境不同（一个在主树、一个在 worktree）的对照里，环境变量未被隔离。
- **伪影 2**：face-diff 归因默认 bin 内容＝声明刀面，但共享主树的 bin 是
  全树快照；多席并行时「bin 烘焙了谁的在飞编辑」必须显式核证。

## 解决方案

- worktree 隔离电池/腿发射前：`rsync -a --link-dest=<主树语料> <主树语料/>
  <worktree 语料/>` 硬链接补齐（同盘秒级、只增不删、runner 只读安全）；
  构建前置同理——worktree `.cargo/rusty_v8/archive` 必须实体复制
  （`cp -L`，符号链接自指向会 panic NotFound）。
- **净构建反证门**：任何归因构建必须验证 bin 内容标记——对 fix 构建验证
  刀面唯一串在 bin 中（如 close-final 环局部变量名），对净构建验证该串
  计数为 0。`git cat-file blob HEAD:<file> > <file>` 后未重验源文件 md5
  的「净构建」不作数。
- 归因对照必须**同环境同语料**：净 bin 拿到主树 CWD 复跑一次（runner 支持
  `--wpt-data` 或 CWD 解析），排除语料 vintage 因素后再谈 bin 差异。
- 快照 bin 归因前先回答「bin 烘焙了谁的在飞 WIP」：多席并行时单文件
  worktree 电池是唯一归因净环境；主树快照 bin 只可用于发射窗内自证。

## 避免方式

- 单页腿输出行数/字节数先于 fail 名单判读：172B 级输出＝环境伪影签名
  （对照电池腿正常页级日志量级），直接查语料/资源存在性。
- face-diff 的 GONE/NEW 双向都要看：GONE 远超预估修复面（206 vs 13）＝
  基线代际错位红旗，立即停止归因、先对齐基线代际。
