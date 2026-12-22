---
date: 2026-12-23
modules: scripts,tests/wpt-runner
---

# 电池腿继承 flock fd 臂死后台仍持锁

## 问题描述

k520 电池 v1：驱动壳死后遗留的 POST wc 孤儿腿（timeout→test-guard→runner 三层链）继续运行 40 分钟，期间电池 v2 发射即 `BATTERY-ABORT: lock held`。根因不是有第二个驱动，而是孤儿腿**继承了电池脚本的锁 fd**。

## 根因分析

电池脚本用 `exec 9>lockfile; flock -n 9` 持锁。bash 的 `exec` 打开的 fd 无 close-on-exec 标志，后续 `run()` 派生的 timeout/test-guard/runner 子进程整链继承 fd 9。OFD 锁的释放条件是「该 open file description 的最后一个引用关闭」——驱动壳死了，但孤儿腿还开着 fd 9，锁就一直被持有。后果链：锁等待者全部 ABORT → 各席误判「有并发驱动」→ 重复发射 → 双实例 flock 排队 → 误杀他席 flock 子件 → 共享 log 落下伪 ABORT 行。

## 解决方案

1. 电池腿发射行加 `9>&-`：腿子树不继承锁 fd，脚本自身死亡即释放锁（k520-battery2.sh 已落地此修，根治 v1 形态）。
2. 等待锁用有界 `flock -w <timeout>` 替代 `flock -n` 即弃：锁被正常占用（前腿在跑）时等待而非 Abort，序列化天然合法并发。
3. 判读侧：共享电池 log 里的 `BATTERY-ABORT` 历史行不都是终态信号（撞锁弹开行、kill 伪象「lock wait timeout」都可能入账），终态只认本轮发射实例自身写出的 `BATTERY-PASS/FAIL` + 回执，判读窗口按发射时刻字节偏移锚定。
4. 双实例已排队时收敛：杀「自己发射的实例树」（bash + 其 flock 子件按 `ps --ppid` 核对归属，勿凭 pid 相近猜测），先到者保持单驱。
