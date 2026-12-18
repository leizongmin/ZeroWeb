---
date: 2026-12-19
modules: tests/wpt-runner
---

# /proc/PID/exe stat 在 overlay 上是视图伪象——运行中进程谱系核对用内容哈希

## 问题描述

A/B 全量腿轮次中，核验一个"疑似早死"的 runner 进程（`zero-wpt-runner`，nohup 脱离）所跑二进制的谱系：`stat /proc/PID/exe` 与盘上 `target/release/zero-wpt-runner` 三字段全部对不上——st_dev 设备号不同（1048594 vs 154）、st_ino 不同（757940170 vs 126387459）、st_mtim 反常（进程启动后 7 分钟才"变新"，像被原地改写）。按 stat 字段推断会得出"运行中被替换成另一份构建"的错误结论，进而把这条腿的产物判为废谱系。

## 根因分析

工作目录位于 overlayfs。`/proc/PID/exe` 是 magic symlink，对它 stat 时内核直接解引用到底层文件，但返回的是 overlay **upper 层视图**的 st_dev/st_ino/st_mtim；而从挂载点路径 stat 同一文件走的是 overlay 挂载视图，inode 号与时间戳表示不同源。三个字段全部漂移是视图差异，不是文件被替换——两个"inode"指向同一份文件内容。

同轮次还有一个伴生坑：工作产物 JSON 被 `rm` 后，长跑进程的 stdout fd 仍指向已 unlink 的 inode；runner 的 JSON 缓冲到退出才 flush，进程一退 inode 即释放，数据不可回收（`cat /proc/PID/fd/1` 只有在数据已写出的窗口内可读，而缓冲写恰好发生在退出瞬间）。

## 解决方案

- 运行中进程的谱系核对不做 stat 字段比对，用内容证据定谳：
  `sha256sum /proc/PID/exe target/release/<bin>`——读的都是文件内容，哈希一致＝同一份代码；
  再加标识符指纹双向核（`rg -a '<新引入标识符>'`，见二进制指纹经验），确认是哪一代构建。
- 长跑产物文件不要在进程存活期间 `rm`/重建同名路径；确需清理时先 `pgrep`/`ls /proc/*/fd` 确认无进程持该文件 fd，或直接换新文件名，避免"进程还活着、输出落进已删 inode"的静默丢失。
- 判定一个 nohup 腿是否真死，以 `ps -eo pid,etimes,args` + `/proc/PID` 存在性为准，不依赖哨兵文件的残迹输出（竞态双发会留下误导性的 rc/DONE 行）。
