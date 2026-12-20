---
date: 2026-12-04
modules: scripts/test-guard.rs, Makefile（make test）, 质量门禁
---

# test-guard --compile-first 是二进制级 fail-fast：cargo --no-fail-fast 不生效，历史门禁腿均为前缀覆盖

## 问题描述

`test-guard --compile-first ... -- cargo test --workspace ... --no-fail-fast`（`make test` 及所有手搓门禁腿的标准形态）实际行为是**在首个失败的测试二进制处整腿停止**：compile-first 模式先编译收集全部测试 artifact，再由守卫逐个直接运行，runner 循环（`scripts/test-guard.rs`，`for artifact in artifacts` 段）对任一非零退出立即 `return`。命令行里的 cargo 层 `--no-fail-fast` 只进入编译命令、从不转发到 runner——所有 compile-first 腿都是「首失败二进制之前的前缀覆盖」，不是全量。

后果具有隐蔽性：失败二进制恰好排在 artifact 序列后段时（如 r5467 位于第 103/213 位），腿看起来「101 套件、失败集与对照恒等」，实为截断。2026-12-04 pr311 合并同步中发现：同一 head 的全量重跑（去掉 `--compile-first`）失败集从 {r5467} 扩到 41F；wslib 腿从 7 个二进制扩到 29 个。历史 `make test` 同样受此影响，全仓在 2026-12-04 前不存在真全量腿。

## 根因分析

1. runner 循环失败即返回（fail-fast by design，但未文档化）：quality-gates.md 仅写「先在不设内存阈值的阶段编译，再保护测试运行」，未提停止语义。
2. `test_runner_args` 只提取 `--` 之后的 libtest 参数；`--no-fail-fast` 是 cargo 层参数，编译阶段无意义，运行阶段（守卫自跑 artifact）无 cargo 参与，该旗标彻底丢失。
3. artifact 顺序为编译完成序（非字母序），跨运行不稳定——「失败排在最后所以腿完整」的偶然正确不可依赖。

## 解决方案

- **需要真全量覆盖的腿**：去掉 `--compile-first`，让 cargo 自己运行全部测试二进制（`--no-fail-fast` 实效）；守卫非 compile-first 路径仍对整棵进程树执行 per-proc/总内存与墙钟监管（250ms 轮询、超限杀树 rc=124），监管力不降。
- **截断腿可继续用于快速反馈**（首失败即停语义本身合理），但不得把其 result 行数当作全量覆盖证据；「失败集恒等 ⇒ 零回归」论证仅在对照双方覆盖面相同时成立。
- 后续改进候选：守卫识别并转发 `--no-fail-fast`（runner 循环失败仅记账、结束统一返回失败码），或在 quality-gates.md 明示 compile-first 的 fail-fast 语义。

## 关联事故（同日发现的守卫配套坑）

- **编译段内存峰值**：非暖编译腿 8-16 路并行 rustc/链接峰值 ~18G，5 秒内顶破守卫 total-mem 8G/16G（rc=124、腿零输出）。全量腿重编译时用 `cargo -j 4` ＋ total-mem 20G＋systemd scope 32G。
- **rustc 增量缓存 ICE**：`failed to load disk-cached value for green node externally_implementable_items(zero_browser)` 两次复现（与源码无关，gate 与补腿各一次），`CARGO_INCREMENTAL=0` 重跑即绕过。
- **standalone bin 线协议失配**：测试进程 spawn 的 `target/debug/zero-renderer` 等 standalone bin 若是其他 flavor（如 quickjs）旧构建，与测试库协议不匹配，表现为集成测试整批 60s 超时（2026-11-08 learning 的姊妹形态）——跑 spawn 型集成腿前先 `cargo build -p zero-renderer -p zero-compositor -p zero-image-decoder -p zero-media-host` 刷新。
