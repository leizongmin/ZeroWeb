---
date: 2026-12-18
modules: build-gates, zero-wpt-runner, zero-render-foundation
---

# rust-lld 损坏 rlib 惰性加载潜伏——collect2 空消息折叠真诊断，build-out 产物 cargo clean -p 定向修复

## 问题描述

k433b 落库电池 r1/r2 轮（2026-12-18）B' 臂 `cargo build --bin zero-wpt-runner` rc=101，日志在 `collect2` 行后无任何具体错误（真诊断被折叠）。同 clone 此前多次链接成功，损坏似乎「凭空出现」。定位后发现 `target/debug/build/tiny-skia-path/d72aa6f014ae4440/out/libtiny_skia_path-*.rlib` 成员 /390 节表损坏（`sh_offset=0x3700000000005170` + `sh_size=0x3700000000000066` 远超文件大小 0x42bd8）。同轮扫描还命中 6 个 v8 族损坏件（`gn_out/librusty_v8.a` + `build/v8/*` ×5，`section[40/41]` 同形越界），但它们并未阻塞链接。

## 根因分析

1. **真诊断被折叠**：rc=101 日志只有 `collect2` 后空消息时，不要相信「无错误信息」。手动重跑同构建并保留全量输出，`grep rust-lld` 才能显形真诊断（本例 `section [254] sh_offset ... + sh_size ... exceeds file size`）。管道 `| tail` 既吞退出码也吞中间诊断（r1 正是 `systemd-run ... cargo build | tail -2 ||` 把失败吞成静默）。
2. **lld 对 .a/.rlib 成员惰性加载**：归档成员只在被引用符号命中时才解析。损坏成员若从未被引用，链接持续成功——v8 族损坏件 mtime 早于当天多次成功链接，属潜伏非瞬态。「此前链过＝全部产物健康」不成立。
3. **损坏件在 build-out 不在 deps**：tiny-skia-path 的 rlib 由 build script 产出到 `target/debug/build/<pkg>/<hash>/out/`，肉眼排产通常只盯 `target/debug/deps`，会漏。越界偏移形如位翻转/写入截断，本例建档 mtime 当日凌晨。
4. 扫描器命中 ≠ 当前致命：扫描按 rust-lld 同签名（节表 `sh_offset+sh_size > 文件大小`）逐 ELF 核对，会同时报出「潜伏未引用」与「下次引用即炸」两类。命中清单是库存不是判决。

## 解决方案与避免方式

- 定向修复：`cargo clean -p <包名>` 删该包全部产物（含 build-out），重建即绿（本例 clean 后 rebuild rc=0 8.78s）。不要 `cargo clean` 全量——workspace 全重链以十分钟计。
- 扫描脚本可复用（镜像 lld 签名，逐 ELF 解析节表核对越界）：
  ```python
  # 读 ELF 头 e_shoff/e_shnum/e_shentsize，逐节取 sh_offset+sh_size，
  # 任一 > os.path.getsize(path) 即报 section[i] 越界
  ```
  对命中件先做独立抽取验证再定性；v8 族命中记档为潜伏风险，链接报 `atomic.o` 符号缺失时优先怀疑并重解 download archive（注意 `RUSTY_V8_ARCHIVE` 不得指进被消费的 target 目录，见既有先例）。
- 无人值守构建一律直捕 rc＋全量日志（`systemd-run ... cargo build > log 2>&1; rc=$?`），失败时 `tail` 只用于摘要展示，门禁判断读 rc。

