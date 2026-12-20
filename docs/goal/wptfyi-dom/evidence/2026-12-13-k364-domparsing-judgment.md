# k364 判读收账：domparsing gap-batch1 替换补齐＋innerhtml-mxss 页锚端口化

蓝图：[2026-12-13-k364-domparsing-token-substitution-mxss-anchor-blueprint.md](2026-12-13-k364-domparsing-token-substitution-mxss-anchor-blueprint.md)。
电池工件：[k364-battery/](k364-battery/)（BASE/NEW 各 7 腿日志＋exit＋链日志＋3 solo 日志＋judge 脚本）。

## 字节绑定链（三 bin）

| bin md5 | 树 | 证据 |
|---|---|---|
| `c3d1528e001372662cadb16369da80ce` | BASE＝k363 落库锚 `04138e177` | 链日志头 `bin_md5=`（05:16:49），dp 腿 3071P/336F/7T 与 v3.2 预测逐数一致；verifier 席字节审计 green |
| `fe017dbad8e6a8d75a01f685be26f3d9` | NEW＝`c776e41c3`（cherry-pick 刀体 onto 50c5bcc44） | 链接 05:44:33→链绑定 05:44:38，dp 腿首 `cargo Finished 0.19s`＝链中零重建；bin 内含刀字面量 `domparsing/innerhtml-mxss`（verifier 核） |
| `35989ee172295ccda78314ac212de76f` | 落库树＝`e5e0f3d9f`（rebase 后 HEAD） | mxss solo＋两 spot solo 绑定此 bin（下节） |

BASE/NEW 链全 14 腿完跑（exit=2＝runner F>0 计数出口，两臂一致）。链间零并发腿
（接管窗静默判据满足）。

## 主判（domparsing 腿）

- P 3071→**3101**（+30）；F 336→306（−30，**newF=0**）；T 795 字节恒等（Δ=0）。
- changed-set 面检：comm −30 行**全部**为 `domparsing/innerhtml-mxss.sub.html` href 断言
  （`href before/after setter` 族）；逐行反投影 NEW log Pass 行 30/30 全中。
- mxss 页：30P/30F → **60P/0F**。

## 保险腿（六腿 changed-set 必空）

tt（2963P）、imp（44P）、cors（116P）、san（1641P）、sri（33P）、quirk（6389P）
F/T 逐字节 comm 恒等——纯不变量绊线零触发。tt navigate-005/006 T 行恒等。

## 混入字节面与隔离证据

NEW 臂树含同期合流增益（k365 css place-*、DC-3 C 腿 net-api 通道）；落库 HEAD 另含
rt-sub timing（`8b4160bfa`，改动面仅 performance_api 通道＋anchor 链 timing 谓词行）与
R136 docs——三者对 7 腿路径不可见，san/sri/quirk 空绊线实证零泄漏。BASE/NEW 差异面
恰为刀体（cherry-pick patch-id `a3a67a78` 与隔离 worktree 原刀 `d17ebcee2` 恒等，verifier 核）。

## 落库树 solo 三臂（bin `35989ee1`）

- `FILTER=innerhtml-mxss`（domparsing）：**60P/0F/0T**——落库字节直接复认。
- k363 欠账 spot 两臂（post-rebase 复核）：`FILTER=xml-serialization` **26P/0F**、
  `FILTER=scoped-custom-element-registry-serialization` **25P/0F**——k363 修复跨合流恒在。

## 工程门禁与记账

- `cargo fmt --all -- --check` 零 diff；`make guarded-clippy`（workspace `-D warnings`）PASS。
- 计分：domparsing 面 **+30P**（pin 31597693 口径）。
- 工件时序注：刀体 wip 预暂存提交在 rebase 后为 `e5e0f3d9f`（原 `c776e41c3`），电池收口
  时已推送，标题按预暂存原样保留不重写；本判读文档＋master.md 收账为后续 docs 提交。
- 判读席位注：BASE/NEW 链与 judge 提取由前一席位完成（06:10，`judge-k364.sh`），
  本席逐项重放 comm 计数与 face check 全一致（`j-*` 提取文件 06:10 与本席重算逐数等）。
