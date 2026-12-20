---
date: 2026-11-29
modules: zero-wpt-runner
---

# WPT 语料接线防双计核证必须对全源码根集做前缀匹配

## 问题描述

wptfyi-html 批三十三（2026-11-29）为 html-syntax 通道接线 `html/canvas/offscreen/canvas-context` 根并拉取语料后，才发现该目录的 `.html` 页早在批七就被另一 goal 域（canvas-2d）的 `run_canvas_cases` 批七链 `CANVAS_OFFSCREEN_SUBDIRS` 列根（`testharness.rs` 「offscreen 主线程 .html 面」）。批七列根时语料不在盘、从未实际跑过，因此双计处于潜伏态；批三十三拉取语料后两通道同时扫到同一 14 键——聚合报表将双计 14 键 14 subs。批三十三接线时的防双计核证只查了同 goal（wptfyi-html）内的 html 系三套件（infra/html-semantics/syntax），漏了跨 goal 通道根。

## 根因分析

1. **核证面取窄了**：批六确立的「防跨套件重复计账核证」在历次接线中被执行为「查同 goal 的姊妹套件扫描根」，但 runner 二进制是全 goal 通道共用的一棵源码树（`testharness*.rs` 内 206 个目录根分属 wptfyi-html、canvas-2d、editing、navigation 等多个 goal 域）——任何新列根都会与全树根竞争同一批语料文件。
2. **「列根但零在盘」是潜伏态**：`fetch` 脚本（供料）与 `SUBDIRS`（认领）是分离的两件事。一个通道列根多年但语料从未在盘时，它仍是有效 claim（跑起来即入账）；新接线拉取语料的动作会同时给所有列根通道供料——供料方必须扫描「谁也列了这个根」。
3. 定向腿实证是唯一可靠判据：批七链先 claim 的确认来自 `testharness-canvas offscreen/canvas-context` 定向腿跑出 14 键全过（rc=0），源码静态阅读只能提示嫌疑。

## 解决方案

- **接线前核证**：新列根/新拉取前，对 `tests/wpt-runner/src/testharness*.rs` 全部目录根常量做最长前缀匹配（`grep -rn '"<目录前缀>' tests/wpt-runner/src/*.rs`），命中即视为他通道先 claim——`.html` 让渡给先 claim 通道、本通道只收其余键形（`.any.js` 双腿等），用 skip 谓词目录门排除（批十八「.html 形不入本通道」口径同款）。
- **接线后验证**：`testharness-canvas` 类姊妹套件定向腿（同 FILTER）跑一遍，确认让渡面确实在新通道账内、本通道只出预期键形。
- 先 claim 判据按「列根在先」而非「实际跑过」——零在盘的列根通道仍持有 claim（其枚举链会在语料到位后立即入账）。
- 同形先例：microtasks `.html` 让渡 html-semantics 套件（scripting-1 根递归）、import-attributes window token 让渡（腿级分道限制）。wptfyi-html 批三十三勘误四为完整案例。
