---
date: 2026-12-20
modules: infra, layout-engine
---

# target/ 磁盘膨胀三联：build OUT_DIR 永不回收、guard 双级失灵、phantom compile error 判读

## 问题描述

2026-12-20 渲染流域接手轮跑 `make reftest-upstream` 时被 `target-disk-guard` 拦截：target/ 达 174G（阈值 50G）。排查发现三件事叠加，各自都会让无人值守轮空转或误判：

1. **build-script OUT_DIR 永不回收**：`target/debug/build/zero-layout-engine/` 独占 83G、zero-engine 36G、zero-integration-tests 23G——每次 fingerprint 变化（feature 组合、依赖更新、码面改动触发 build.rs 重跑判定）cargo 新建一个 `build/<pkg>/<hash>/out`（layout-engine 的每个 ~500MB），旧 hash 目录永不清理，数百个累积。
2. **guard 两级都不合身**：第一级只删 `incremental/`（本例仅 486M，杯水车薪）；若并发还有 cargo 在写 incremental，`rm -rf` 报 ENOTEMPTY 使 make 直接中止（重活没跑成，盘也没清）。第二级是全量 `rm -rf target/`，代价是 30 分钟级冷启动且误伤 release runner。
3. **phantom compile error**：legs 后台验证与目录清理并发时，cargo 输出 `error: could not compile zero-webview (lib) due to 1 previous error` 但**不显示任何错误正文**——这是构建状态被中途删除（.fingerprint/deps 消失）的典型症状，不是源码错误。

## 根因分析

- cargo 的 build-script 输出按内容哈希存目录，旧哈希一旦 fingerprint 失配就成孤儿；cargo 没有 GC。
- ENOTEMPTY 的成因是 `rm -rf` 遍历删除时有并发写者（同树遗留的 setsid 后台腿验证 + 守卫同时跑），目录边删边长。
- 「1 previous error 无正文」出现在 rustc/cargo 的文件在编译中途被第三方删除时：cargo 汇总错误计数但错误详情已随被删状态丢失。**判别法：对同 crate 直跑一次 `cargo check -p <pkg>`——通过即 phantom（构建状态损坏），失败才是源码问题。**

## 解决方案

- **清理路径（保产物）**：确认无并发 cargo（按 /proc cwd 甄别，防误杀兄弟流）→ `rm -rf target/debug/build target/debug/incremental`（OUT_DIR 与增量缓存纯可再生，171G 级回收）→ 保留 `target/release` 与 debug 根部二进制。不要等 guard 第二级全量擦。
- **跑重活前先看盘**：`du -sh target/debug/build/* | sort -rh | head`，build/ 超过几十 G 先清再跑，避免 guard 在重活中途点火。
- **并发纪律**：接手轮先按 `/tmp/<任务目录>` 与 `pgrep -f 'cargo|rustc'` + /proc cwd 枚举同树遗留进程；有遗留腿验证在跑时不要触发会动 target/ 的 make 目标（guard 或清理），等 `.done` 旗标。
- phantom error 判别（见根因分析第 3 点）后再决定是否重跑验证腿，避免把构建状态损坏误记成「零webview 编译坏了」去找源码问题。
