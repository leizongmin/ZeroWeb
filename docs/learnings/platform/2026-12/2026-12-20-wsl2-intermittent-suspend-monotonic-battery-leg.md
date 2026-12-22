---
date: 2026-12-20
modules: wpt-runner, tooling
---

# WSL2 宿主间歇挂起拖垮 monotonic 口径长腿——utime 采样校准＋窄域双臂闭环

## 问题描述

k471 全量电池 B 腿（cap 1500s）发射后 ~70 分钟墙钟仍未完跑：runner 进程 `%CPU` 恒显 108%（累计均值滞后假象），`ps etime` 与 `date` 墙钟读数互相矛盾（同一进程 etime 只涨 27s 而墙钟过 16min），A 臂同语料腿仅 895s 即完跑。

## 根因分析

WSL2 宿主间歇挂起：挂起窗内内核 monotonic 时钟与进程 utime 一并冻结，恢复后继续。表现分层：

- `timeout`/`test-guard` 按 CLOCK_MONOTONIC 计时，预算真实消费但速率被挂起拉长 N 倍墙钟——腿不是死锁，只是「真实时间」远小于墙钟。
- `ps etime` 基于内核 boot 相对时间，与 `date` 墙钟（被时钟同步拨动）读数脱钩，两者都不可单独信。
- 判死假象：`%CPU` 是累计均值，冻结期不回落；零输出＋高 %CPU 在此环境下不再是「健康推进」的充分证据。

## 解决方案

1. **utime 采样校准真实进度**：`awk '{print $14}' /proc/<pid>/stat` 两次间隔采样，增量 ticks ≈ 间隔内真实 CPU 时间（100 ticks/s/CPU，×1.05 满载）；累计值 `/105` ≈ 腿真实已跑秒数，与 guard 上限（1470s）对表判断还剩多少真实预算。
2. **停滞则转窄域双臂快电池**：utime 增速低于采样间隔量级（本例 15min 墙钟仅 +13s CPU）时，杀腿链（timeout+guard+runner 三 pid 齐杀防孤儿）收口 ALL-DONE，改跑窄域（机制核心暴露面 4 页）双臂——本例四腿＋A 臂增量构建仅 15 秒真实时间完跑。
3. **窄域判读自洽锚**：窄臂复用全量电池已冻结的 bin（B 臂零构建；A 臂重建后核对 bin md5 与全量 A 臂一致 a2024fd65），窄域腿与全量基线语义同源；判读门（NEW-F=0、目标页精确 FLIP、哨兵页恒等）在窄域内闭环，全量 A 臂作域级回归基线。
4. 判读工件不受影响照常 `grep -a` 提取（log 含 NUL 的 binary 截断雷另行记档）。

## 适用条件

无人值守长腿在 WSL2/笔记本类环境（宿主可能间歇挂起）发射时，等待器应轮询 summary marker 而非按墙钟估算完成时间；跨腿时间对账一律用 utime/summary 时间戳，不用 ps etime 或 wall clock 差值。
