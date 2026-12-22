---
date: 2026-12-22
modules: （无代码面——环境判读）
---

# WSL2 挂起边界 ps ELAPSED 不可信，进程活性用 fuser//proc fd 锚

## 问题

WSL2 宿主挂起/恢复边界上，`ps -o etime` 输出与 wall clock、systemd `ExecMainStartTimestamp` 互相矛盾：同一 PID 的 etime 在连续采样间跳变（00:36→01:40→05:40，均远小于 journal 记录的真实存活时长），而 `ExecMainStartTimestamp` 显示进程早已启动。按 etime 判「进程刚被重启」会推出与 journal 冲突的错误时间线，排查被引向「谁在反复重启 unit」的死胡同。

## 根因

`ps` 的 ELAPSED 基于 `/proc/uptime` 差值。WSL2 挂起期间内核 uptime 冻结（与 [WSL2 挂起墙钟脱钩] 同族的单调时钟问题），恢复后 uptime 与真实时间脱节，etime 随采样点落在挂起边界两侧而乱跳。wall clock（`date`、journal 时间戳）不受影响。

## 解决

- 进程存活与归属判定用 `fuser -v <file>`（锁/执行件持有者）、`ls -la /proc/<pid>/fd/`（fd 指向）或 `readlink /proc/<pid>/cwd`——这些直接读内核对象，无时间推导。
- 时间线重建只认 wall clock 锚：`date '+%T'` 现值＋journal 时间戳＋文件 mtime。
- etime 仅作「量级参考」，不作「刚启动/已重启」的判定依据。

## 避免方式

无人值守长窗脚本与取证流程里，凡涉及「进程存活时长」的判断，禁用 etime 单一来源；交叉验证至少一个 wall clock 锚＋一个内核对象锚。
