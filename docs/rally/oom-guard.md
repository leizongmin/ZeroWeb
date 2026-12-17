# OOM 防护（rally / 无人值守开发）

## 背景

某次 css-parser 改动引入「未闭合括号 + EOF」的死循环：声明值收集 loop 里
`group_depth > 0` 时 `Eof` 不 break，`advance()` 越界后 `peek()` 永远返回 Eof，
loop 无限 `push_str`，单进程吃 **47GB 物理内存 / 135GB 虚拟内存**，触发系统级
OOM，内核回收整个 `app-tmux.slice`（含 tmux session），rally 无人值守流程被
反复整垮。本文件记录防护分层。

## 防护分层

1. **L1 测试进程隔离（跨平台，主防线）**：`make test` / `make reftest` 先完成不受
   内存阈值限制的编译，再通过 `scripts/test-guard.rs` 包裹运行阶段；Makefile 各入口
   显式设为单进程 RSS > 4GB 或全树 > 8GB 或总时长 > 900s 即杀掉整棵进程树（退出 124；
   源码默认 6/16GB/1800s，仅直接调用 `./target/test-guard` 且未传参时生效）。
   macOS / Linux 通用，不依赖
   `ulimit -v`（macOS 无效）或 `timeout`（macOS 默认无）。
2. **L2 Linux cgroup 兜底（本文件）**：把 rally / agent / 重型开发命令跑在
   限内存的 systemd scope 内。L1 万一失效（agent 裸跑 `cargo test`、或非测试
   命令爆内存），OOM 只杀 scope，不动 tmux server。
3. macOS 无 cgroup，仅依赖 L1。

## L2：在限内存 scope 内开发（仅 Linux）

本仓 Makefile 提供 24G 默认上限的快捷入口：

```bash
# 开一个受限开发 shell；后续 cargo/build/test 命令都留在该 scope 内
make dev-guard

# 把常用重型入口整体放进受限 scope
make guarded-test
make guarded-clippy
make guarded-browser
```

可通过环境变量临时调整：

```bash
make dev-guard ZW_DEV_MEMORY_MAX=20G ZW_DEV_SWAP_MAX=0
```

并行两个独立 clone 开发时，每个 clone 各开一个 guarded shell。tmux server 保持
在 guarded scope 外，避免某个 clone 的 cargo/rustc/runner 失控时连带关闭 tmux。

## L2：在限内存 scope 内跑 rally（仅 Linux）

```bash
systemd-run --user --scope --unit=rally-oom-guard \
  -p MemoryMax=24G -p MemorySwapMax=0 \
  rally run "你的任务" -w ~/work/ZeroWeb
```

- `MemoryMax=24G`：rally + agent + cargo test 全树硬上限；双 clone 并行时给
  系统 / tmux / 另一个 clone 保留足够余量。
- `--scope`：当前进程树归入新 scope，OOM 时 systemd 只杀该 scope 内进程。
- tmux server 不在该 scope，不受影响——这正是「整垮 session」问题的根治点。

## 验证 scope 生效

```bash
systemctl --user status rally-oom-guard.scope
cat /proc/$(pgrep -f 'rally run')/cgroup   # 应含 rally-oom-guard.scope
```

## 临时调整 L1 阈值

`test-guard` 阈值可按需覆盖（不改源码）。2026-08-19 起 Makefile 各入口默认
4/8GB（实测运行阶段合法峰值单进程 0.95GB / 子树 2.07GB，留 4 倍余量）：

```bash
# 放宽（大测试，如高并发 reftest-upstream 未降 jobs 时）
./target/test-guard --compile-first --per-proc-mem 6 --total-mem 16 -- cargo test --workspace
# 收紧（更快拦截测试运行时内存异常；不会限制编译）
./target/test-guard --compile-first --per-proc-mem 2 --total-mem 4 -- cargo test --workspace
```

## L3：磁盘占用守卫（target / CARGO_TARGET_DIR / .acceptance）

内存之外的姊妹问题：长时间 rally 循环中 `target/` 与 `.acceptance/` 只增不减，
曾把整块磁盘跑满。`scripts/target-disk-guard.sh` 作为重型 make 入口（build / test /
browser / reftest / product-smoke / bench / Android 构建家族，以及 `guarded-clippy`）
的前置 prerequisite：

- **每次执行**都清仓库根 `core.*` OOM 转储（git 不追踪，堆积无上限；2026-08-18
  实测积了 23 个 / 973MB）。
- `target/` 与 `CARGO_TARGET_DIR` 指向的自定义 target 目录同一策略：占用超过
  **50GB**（`ZW_TARGET_DISK_LIMIT_GB` 可调）时先删除 incremental 缓存；仍超阈值
  再全量清空后继续。选全量清而非按 mtime 部分清：partial 清理破坏 cargo 增量
  一致性，下次构建反而产出更多中间产物。
- `.acceptance/`（本地证据目录）超过 **20GB**（`ZW_ACCEPTANCE_DISK_LIMIT_GB`，0
  禁用）时先删其中嵌套的 Cargo target 缓存（`CACHEDIR.TAG` 标记），仍超则从旧到新
  删除 `.acceptance/<area>/<task>` 任务目录，保留最近 **7 天**（`ZW_ACCEPTANCE_KEEP_DAYS`）
  内有改动的目录；清到阈值内或无可清目录为止，清不动只提示不阻塞。
- 磁盘剩余空间低于 **10GB**（`ZW_TARGET_DISK_FREE_MIN_GB`，0 禁用）时即使 target
  未超阈值也强制清理。
- 阈值内零开销放行（一次 `du`）；守卫自身故障（权限等）放行不阻塞。
- **仅入口前置检查一次**：不在命令结束后复查大产物（如冷编译 `make test` 本身可
  产出 >100GB 测试二进制），在下一次重型 make 入口才会清；直接调用 cargo 的脚本/
  手工命令不经过 Makefile 前置，需要时手动执行 `scripts/target-disk-guard.sh`。
- 跳过：`ZW_TARGET_DISK_GUARD=0`；调阈值：`make test ZW_TARGET_DISK_LIMIT_GB=80`。
- 跨平台：Linux/macOS 原生 bash；Windows 经 Git Bash（Makefile `$(WPT_BASH)`，
  与 fetch-wpt-data 同款入口，见 Makefile 顶部注释）。
