---
date: 2026-12-23
modules: engine
---

# Solo 门锚 PRE-knife census 对刀内净回退盲——须 P 地板＋F 上限双向门锚 best-so-far

## 问题描述

刀k518 family②（elementFromPoint，2026-12-23）r4 轮 solo 判读输出 `SOLO-PASS EFP=3/38 sd NEW-F=0 GONE-F=3`，表面全绿，实为**净回归**：r3 已收 27 脸（30P/11F）被打回刀前形态（3P/38F），solo 脚本却放行。同窗 sd 池 P 从 64 掉到 37（-27P）同样未触发任何门。

## 根因分析

两层叠加：

1. **门语义盲区（主因）**：solo 门的所有集合比较（NEW-F=0）都锚 **PRE-knife census**（刀前 41F 原始基线）。r1-r3 已修的脸在 r4 倒退回旧 failset 后，与 census 差集为「无新脸」——`NEW-F=0` 天然成立。GONE-F 只增不减的语义也放行「收益回吐」。唯一的 F 门是绝对上限 `F<41`（刀前值），38<41 恰过——**上限锚刀前而非锚前轮 best-so-far**，对「部分回退但未劣于刀前」完全失明。
2. **bin 链断假绿（叠加）**：发射壳 `EV=x export PATH=y cmd > "$EV/log"` 前缀赋值语法使 `$EV` 在重定向展开时为空 → 重定向失败 → bash 即刻中止、cargo 从未执行 → solo 跑盘上旧 bin，判读变成前轮判读的复读（POST md5 与前轮同值即链断判据）。

## 解决方案

- **双向门锚 best-so-far**：目标页门改为 `F ≤ 前轮最好 F`（上限收紧）**且** `P ≥ 前轮最好 P`（地板防回吐）。k518 r5 起落为 `F≤3 ∧ P≥38` 双门（solo 脚本注释「r4 假绿教训＝P/F 翻转须双门」）；刀k519 沿用为「预注册门」（NOTICE-k519-family3-seat.md）。
- **sd/wc 池腿补 P 不回退门**：`NEW-F=0` 之外加 `P ≥ 前轮 P`（r4b 的 sd 37<64 即可拦）。
- **链断判据入脚本**：`PRE == POST md5` 即 ABORT（假冻结门）；判读前人工核对 bin mtime 晚于全部刀面文件 mtime。
- **判读纪律**：SOLO-PASS 输出行不作单独采信依据，verifier 对 P/F 与前轮逐项对账（对席solo残数对账）。

## 证据

- `docs/goal/wptfyi-dom/evidence/k518-recon/solo-k518.log`：01:04:25 r4b `EFP P=3 F=38`＋`SD-PARITY P=37 F=64` vs 00:57:53 r3 `EFP P=30 F=11`＋`SD-PARITY P=64 F=37`。
- `NOTICE-k518-family2-seat.md`：r5 判读复核回条（01:09）、r4 席复盘＋补证条目。
- 相关：`2026-12-21-wpt-judge-newf-blind-to-page-timeout`（整页 Timeout 0 判定行假绿）、`2026-12-22-knife-solo-page-set-must-cover-sweep-domain`（页集覆盖不足）、`2026-12-23-gate-criteria-anchor-oracle-truth`（判据锚值漂移）。本条补足第四形：**页集覆盖且判定行齐全时，门锚基线选择错误仍可假绿**。
