---
date: 2026-12-17
modules: scripts/target-disk-guard.sh, .acceptance, build-gates
---

# target-disk-guard 只量默认 target 且只在入口前置：自定义 target 与 .acceptance 静默堆积

## 问题描述

WSL2 磁盘使用排查（`du` 实测）发现单 clone 工作区占 305GB：`ZeroWeb-2/target` 126GB、
`ZeroWeb-2/.acceptance` 58GB、外部 `zw2-k38318-base-arm-target` 85GB。而
`scripts/target-disk-guard.sh` 的日志显示它确实触发过——01:57 `make test` 前置检测
`target/ 82GB > 50GB`，清空后同一次冷编译 4m18s 又把 `target/debug/deps` 建回
124GB（245 个 >100MB 测试二进制，合计 119.8GB），直到下一次重型 `make` 才再清。

## 根因分析

1. **只量一个目录**：守卫默认统计 `$PROJECT_ROOT/target`，`CARGO_TARGET_DIR` 指向的
   自定义 target 目录（base 臂脚本 `export CARGO_TARGET_DIR=~/work/zw2-k38318-base-arm-target`
   且直接调用 `cargo test -p zero-layout-engine --no-run`）完全不在检查范围，堆到 85GB。
2. **不覆盖 `.acceptance/`**：346 个 `k*` 任务目录累计 58GB，主要是历轮冻结的
   `zero-wpt-runner` 二进制（约 190 个目录含 >50MB 文件，合计 48.6GB）和隔离构建
   目录（如 `k341/target-gl` 7.8GB），没有任何清理或保留策略。
3. **只前置不复查**：守卫在命令开始前跑一次，冷编译 `make test` 单个产物规模
   （~120GB）本身超过 50GB 阈值，但命令结束后无人清理；若之后没再跑重型 make 就一直留着。
4. **不感知磁盘剩余**：判据只有 target 目录大小，其他目录（其他 clone、备份、证据）
   把盘写满时守卫不会触发。

## 解决方案与避免方式

`scripts/target-disk-guard.sh` 扩展覆盖（见 docs/rally/oom-guard.md）：

- `CARGO_TARGET_DIR` 指向的目录与默认 `target/` 走同一分级清理（删 incremental → 全量清空），
  并在 `guarded-clippy` 上补前置依赖。
- `.acceptance/` 独立阈值（`ZW_ACCEPTANCE_DISK_LIMIT_GB`，默认 20GB）：先删嵌套
  Cargo target 缓存（`CACHEDIR.TAG` 标记），仍超则从旧到新删除
  `.acceptance/<area>/<task>`，保留 `ZW_ACCEPTANCE_KEEP_DAYS`（默认 7 天）内有改动的目录；
  清不动只提示不阻塞。
- `df` 剩余空间低于 `ZW_TARGET_DISK_FREE_MIN_GB`（默认 10GB）时强制清理 target。
- 仍需注意的边界：守卫只在 make 入口前置运行，直接调用 `cargo` 的脚本/手工命令绕过它；
  自定义 target 目录的脚本应显式调用守卫（或把 `CARGO_TARGET_DIR` 传给 make）。
