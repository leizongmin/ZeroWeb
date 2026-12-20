# 去门＝可达域扩大：放宽准入前必须审计新可达臂的既有守卫完备性

## 日期
2026-12-20

## 模块
engine (js_dom_shim/part15-positional.js), html5ever-local (tree_builder)

## 问题描述

刀k476（plain template[for] 内容随流进区 streaming arm）首演 solo：M2×3 目标案精确翻绿，但 stream-insertion-logic 四个 displaced 案（`<template for> after ref_node displacement does not apply and errors the stream`）出现 NEW-F=4 假红。首轮修复只在 streaming 门（E op 处理点）加锚死守卫，复跑仍是 146P/7F——守卫字节确认已入 bin，说明清扫发生在另一条路径。

## 根因分析

双层可达性事实叠加：

1. **去门＝pop 账域扩大**：html5ever 侧 k438 pop 补发登记原本仅 is= 模板入册（`k438_has_is` 门）。刀k476 L1 去门后全部模板 pop 送达 shim。plain 模板由此获得 pop 账（`popsS[fid]=true`），而刀前 plain 模板 `popsS` 恒假——`flushStashesS` 2576 行直接跳过。
2. **新可达臂缺守卫**：`flushStashesS` 2592 行在 `flushStashS`（其 2228 行有 k354 锚死判）**之前**调 `k438TplForPatchS`，该函数自身无锚检查——批臂 marker 扫描→region 清扫→patch。刀前该臂对 plain 模板不可达＝守卫缺位无害；pop 账送达后立即显影：displaced 案（ref_node 已被流内 script 移除）在 pop 点被清扫 "old"＋patch "new"，write 虽按批臂 trace 正确拒绝，但活树已被污染。

要点：`k438TplForPatchS` 的守卫缺位不是新 bug，而是「旧可达域内被 popsS 门掩盖的潜伏缺口」。锚死守卫加在 streaming 门（新代码）只护新路径，护不了被放宽准入送进新可达域的旧臂。

## 解决方案

- `k438TplForPatchS` 函数头加 k354 同源锚死守卫：判死返 false → 落 `flushStashS` 2228 行 abort（批臂同 trace：不清扫不 patch、write 拒、已随流内容保留）。
- streaming 门（E op 点）同步加锚死守卫：锚死整段门不生效落 stash 批臂（E op 点批臂本就不设 abort——stash 分流晚于 k354 检查点，判死发生在 pop）。
- 复验必须双页对称：目标页（reentrancy M2×3）＋同族邻页（insertion-logic displaced 族）逐页与 A 臂对齐，`cargo fmt --check`／judge 口径同电池。

## 避免方式

任何「去门／放宽准入／扩大登记域」类刀（gate removal、名单扩容、路由放宽）落码前，必须枚举「此前不可达、此后可达」的既有执行臂清单，逐臂核对守卫完备性（锚判／abort 判／消毒判）；刀面验证集须包含新可达域的代表性语料（本例＝displaced 族），不能只验原目标案。字节级验证（grep bin 内守卫标记）只证「代码在场」，不证「路径覆盖」——守卫在场而错误路径仍可达时 grep 全绿。
