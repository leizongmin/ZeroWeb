---
date: 2026-12-01
modules: engine,wpt-runner
---

# 改 shim 后探针验证必须重建 runner 二进制——`-p zero-engine` 不重建消费方

## 问题

刀113（interfaces.html toStringTag）验证链中，探针页断言与已落码的源码行为持续矛盾：
`globalThis.__zwCeValidName` 桥"运行时 undefined"、raw tag 修正"未生效"、carrier 内埋点
（`globalThis.__zwDbg113` 写入）"从未执行"。多轮重建重探均复现同一失败，排查一度误诊为
「桥赋值行未执行／声明区嵌在惰性块内」。

## 根因

shim 的 32 个 part 文件经 `include_str!` 编译进 zero-engine；探针通过
`target/release/zero-wpt-runner` 运行，而它是**独立的 release 二进制**。
`cargo build -p zero-engine --release` 只重编译 zero-engine 自身，不重链 zero-wpt-runner——
探针每次都在跑**旧嵌入 shim**：桥（上一 session 已进二进制）活着、raw 修正与埋点（本 session
新码）缺席。两类症状（旧码存活＋新码沉默）拼出的假象恰好同时支持「桥未生效」与「埋点未执行」
两个错误结论。

定位转折：埋点写入后探针读槽为空 → 反证埋点码不在运行的二进制里 →
`strings target/release/zero-wpt-runner | grep __zwDbg113` 计数为 0 → 重建
`cargo build -p zero-wpt-runner --release` 后计数 1，同一探针即全绿
（raw tag 正确、e2e `[object HTMLElement]`）。

## 解决与避免

- 改动 shim part 文件后的任何探针/定向腿验证，构建命令必须是消费方：
  `cargo build -p zero-wpt-runner --release`（全量腿同理）。
- 预检嵌入新鲜度：`strings target/release/zero-wpt-runner | grep <新引入的标识符>`，
  零命中即二进制过期，不必跑探针。
- 识别形：**探针结果与源码直觉矛盾且新加埋点不触发＝先查二进制新鲜度，再查代码逻辑**；
  「某全局槽 undefined」与「某分支没跑到」在 stale 二进制下会同时成立，极易误诊为
  作用域/执行序问题。
