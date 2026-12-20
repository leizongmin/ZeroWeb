---
date: 2026-12-17
modules: zero-layout-engine, zero-web, build-gates
---

# workspace 门禁形对 standalone `-p --lib` 红集合不透明——k383② 2 红→⑰-base 15 红静默积累

## 问题描述

zero-layout-engine 库测试在两种构建形下红集合不同：workspace 形（`make test`，feature unification 随全 workspace）与 standalone 形（`cargo test -p zero-layout-engine --lib` 单独构建）。k383② 时代 standalone census 在册 2 红（r5507＋layout_box_size_pin）；到 k383⑰-base 时代同形 census 实测 15 红——13 个红（r5166×3/r5215×2/r5216×2/r5315×2/r5379×2/writing_mode abspos×3）在约十四把刀的积累期内从未被任何门禁捕获，每把刀的 fmt/clippy/make test/recon 全绿落库。

## 根因分析

1. `make test` 的 workspace 形根本不运行该 lib 测试 bin（k383⑱ run2 log 中 `zero_layout_engine` 零命中），或以不同 feature 形运行——「95 套件零失败行」对 standalone 红集合是空洞真，不是阴性证据。
2. 刀协议门禁链没有 per-knife standalone census 步骤；在册红集只在偶发 `-p --lib` 探针时才被重估（k383② 恰好做过一次，之后十六刀无人复查）。
3. 积累源是 flexbox/写模式刀面对 abspos 静态位域钉测的附带位移——recon 195 页池（css-align/flexbox 页）不覆盖这些钉测守护的行为。

## 解决方案与避免方式

- 刀面触碰 flexbox、writing-mode、abspos 静态位域时，门禁链追加 standalone census：`cargo test -p zero-layout-engine --no-run` 后直接跑 lib bin（`--skip gpu::`，test-guard 包裹，全程 <1s），与在册红集做集合差分。当前在册（k383⑱ HEAD 定谳）：11 红＝r5166×3＋r5315×2＋r5379×2＋r5507×1＋writing_mode abspos×3。
- 出现计划外 census 时按三步定谳，勿直接归因 face：①env 矩阵（同 bin 换 env 复跑，排除 ZERO_NOPROXY/RUST_MIN_STACK 类环境形）；②base 臂（`git worktree add` 到父提交＋独立 disk `CARGO_TARGET_DIR`，增量重建约 2 分钟，零本树源触——本树有他化身在飞时唯一安全路径）；③红名集合差分（`comm` 定翻面对）。
- k383⑱ 实证：⑱ face standalone 形 P2F=0 且 P2G=4（净修 r5215/r5216 四红）——workspace 形 recon 全绿与 standalone 形净改善可并存，两形需分开记账。
- 2026-12-18 后记（k383⑲）：上述根因 1「workspace 形不运行该 lib bin」的机制应为「test-guard compile-first 产物循环在更早序位的在册红（r5396＝产物序 #22）处 fail-fast 截断，`zero_layout_engine` lib（序 #92）从未轮到」——普查配方与共享门禁影响见 [2026-12-18 test-guard 产物循环盲区](2026-12-18-testguard-compile-first-artifact-loop-failfast-blind.md)。
