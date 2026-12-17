---
date: 2026-12-18
modules: test-guard, build-gates, zero-engine, zero-layout-engine
---

# test-guard compile-first 产物循环首败即返——workspace 腿 287 产物只跑 22，下游腿全盲

## 问题描述

`make test` 的 workspace 腿（`test-guard --compile-first ... -- cargo test --workspace ...`）在每个记录轮次都显示「95 套件账行恰一红在册 r5396＝全 95 跑完非 fail-fast 截断」的形态并落账为门禁证据。2026-12-18 k383⑲ 轮逐产物全普查实测：该腿实际编译 **287** 个测试产物，在册红 r5396 恰好排产物序列第 22 位——所谓「95 套件」只是 fail-fast 在第 95 号产物截断的历史位次，不是目标总数。真实状态＝274 绿 / 13 红产物、87 个红测试，其中 12 个红产物（zero_engine lib 44F、zero_webview 11F、zero_integration_tests 6F、zero_wpt_runner 4F、zero_style_system 3F、zero_render_foundation 2F、t84/r5414/r5415/zero_page_runtime 各 1F）与 renderer lib 腿 13F、browser bin 腿 35F 从未被任何门禁轮次看见。给 cargo 加 `--no-fail-fast` 无效。

## 根因分析

1. test-guard `--compile-first` 是**两阶段自有协议**，不是给 cargo 传旗标的透传层：阶段 1 用 `cargo_test_compile_command` 重建 `cargo test --no-run --message-format=json` 编译全部测试产物；阶段 2 **不再运行 cargo test**，而是 `compile_cargo_tests` 枚举产物（test=true executable、sort、dedup）后自有序 `for artifact in artifacts` 逐个直接执行，**首个非零退出即 `return` 该退出码**（scripts/test-guard.rs compile-first 分支）。`--no-fail-fast`、`--workspace`、`--exclude` 等旗标只被阶段 1 消化，阶段 2 根本不存在对应语义。
2. 截断位次由产物名排序决定（如 `r5396_*` 排第 22、`r5166_*` 排更前），同一在册红在不同轮次可以呈现「22 套件」或「95 套件」等任意截断形态——历史账「全 95 跑完非 fail-fast 截断」是把截断位次误读成总数。
3. make 层面：workspace 腿红 ⇒ `make: *** Error 101` 中止 ⇒ renderer bin/lib、browser bin、cdp 等后续腿结构性从未执行（红库多年积累的另一半来源，与 [2026-12-17 standalone 盲区](2026-12-17-workspace-gate-blind-to-standalone-lib-reds.md) 互补：该文「不运行该 lib bin」的机制实为「被截断挡在序位之后」——k383⑲ 普查证 `zero_layout_engine` lib 产物在 workspace 腿集合内且其 11 在册红双臂恒等复现）。

## 解决方案与避免方式

- 门禁证据需要「除在册红外零新红」时，用逐产物全普查配方（k383⑲ 实证，全程约 4 分钟）：
  ```bash
  cargo test --workspace --exclude zero-browser --exclude zero-renderer --no-run \
    --message-format=json | python3 -c '…提取 profile.test==true 的 executable…sort…'
  while read -r a; do
    ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 300 -- "$a" --skip gpu::renderer:: --skip <Makefile 同款 skip> || true
  done < artifacts.txt
  ```
  每产物独立守卫、失败继续、集合差分对账；红集对质用双臂（face 在树 vs `git checkout HEAD~1 -- <face 文件>`）逐字 diff，红行仅墙钟秒差、OK 行 md5 恒等＝face 零新增红。
- 把 `make test` 的「RC=2＋截断形态账行」读成**下界证据**（跑过的产物里恰 N 红），不是「全量零新红」的证明；需要全量证明时必须走普查配方。
- 修 test-guard 阶段 2 支持 continue-on-failure 或让 `--no-fail-fast` 穿透（产物循环收集全量失败再汇总退出码）是基建刀，属共享门禁语义变更，需双流碰头后统一落。
