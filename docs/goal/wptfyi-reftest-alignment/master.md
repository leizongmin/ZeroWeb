# wptfyi-reftest-alignment 控制面

2026-12-29 · **Active**。归属 rendering-compat；共享语料、分片和产物绑定按 [同版本对账方案](../../compat/wptfyi-aligned-reconciliation.md) 执行。当前状态：2026-12-29 用户决定直接切到与 Chrome 一致的 WPT 版本 `378208ebc4...`，全部 WPT fetch/import pin 已统一切换并审计通过；M0–M3 工具与 M4 周跑 drift-check/reftest 六片计划绑定审计已落地，离线专项门禁 PASS；pinned 六片、R1 子集/多目录 oracle、R2 合成正/反例与 M3 旧/新 pin 单轮桥接已有真实证据；全量 Chrome oracle 继续扩展；全量 FR-8 三轮已完成（`noise_free=false`，flaky_old 73/flaky_new 66，confirmed 41/78，差异不作引擎改进），不伪填。历史成绩不改。

## 里程碑

| 阶段 | 状态 | 交付与证据 |
|---|---|---|
| M0 版本审计 | 离线完成 | `wptfyi-aligned/lock.json`（完整 SHA `378208ebc46feee452369329e2c06599f1d27ac8`、三家 run id/版本/OS/URL/summary SHA-256）；`wptfyi_aligned.py lock/verify-lock/audit-pins`；87 脚本/90 处 WPT pin 全部统一 @ 378208 |
| M1 语料试点 | 真实语料锁完成（reftest） | pinned 378208：75,792 文件/28,648 case，corpus digest `2171139e…`，manifest SHA `aeeba7df…`，`corpus-verify` 通过；摘要入库，完整锁本地 `/tmp` |
| M2 结果完整性 | 工具完成 | `wptfyi_integrity.py` 精确身份/歧义变体/互斥切片、分片计划与聚合守恒/缺片诊断/绑定校验 + `self-test`；`coverage` 双口径 `metrics_v2` 与冲突待复跑；`wptfyi_strict.py` 严格逐子测交集自测；test262 六片 filter 尾 `/` 边界去重 + discover 硬校验 |
| M3 双基线桥接 | 真实桥接完成（单轮） | 旧 pin 315976（69,010 文件/26,324 case）→新 pin 378208（75,792/28,648）同二进制完整六片与绑定审计；`pin_delta` 3,194（新增 2,544/删除 220/未验证改名 224/资源变化 63/fail→pass 71/pass→regression 72）；`engine_delta` 0；默认 pin=new 且旧验收记录保留；摘要 `reftest-pin-bridge-summary.json`；CI/local 243 项跨环境波动单独注明 |
| M4 持续对账 | R0 真实六片完成，CI 快照已成功发布 | pinned 378208 计划 28,648（六片 4810/4706/4728/4883/4749/4772 与 runner 一致），`audit --require-binding` complete/publishable=true、diagnostics=0；账本普通 23,089/严格 14,086/近纯色 1,284/非严格 8,178/失败 5,559；历史 run 52319979916 同语料账本 22,986/14,101/1,329/8,020/5,662 作为引擎差异对照；R1 已用同版本 Chrome 159.0.8154.112 对 pinned 子集诊断：css/css-shapes 245 案（236 有 oracle）严格 8/近似 29/不一致 199，近纯色可疑 0；css/css-tables 181 案严格 19/近似 95/不一致 67（oracle-pass 114→credible 102，退化 12）；css/css-position 260 案严格 40/近似 132/不一致 88（oracle-pass 172→credible 165，退化 7）；css/css-grid 1861 案严格 172/近似 588/不一致 1100（oracle-pass 760→credible 750，退化 10，缺 oracle 1）；css/css-flexbox 945 案严格 152/近似 563/不一致 199（oracle-pass 715→credible 692，退化 23，缺 oracle 31）；css/css-backgrounds 585 案严格 233/近似 182/不一致 169（oracle-pass 415→credible 374，退化 41，缺 oracle 1）；css/css-transforms 795 案严格 173/近似 464/不一致 158（oracle-pass 637→credible 590，退化 47）；css/css-multicol 472 案严格 76/近似 250/不一致 146（oracle-pass 326→credible 319，退化 7）；css/css-images 497 案严格 152/近似 149/不一致 196（oracle-pass 301→credible 289，退化 12）；css/css-values 228 案严格 50/近似 110/不一致 68（oracle-pass 160→credible 137，退化 23）；css/css-ui 945 案严格 142/近似 741/不一致 62（oracle-pass 883→credible 700，退化 183）；css/css-text 1923 案严格 412/近似 492/不一致 680（oracle-pass 904→credible 885，退化 19，缺 oracle 339）；css/css-break 1236 案严格 28/近似 456/不一致 752（oracle-pass 484→credible 476，退化 8）；css/css-overflow 773 案严格 90/近似 348/不一致 335（oracle-pass 438→credible 411，退化 27）；css/css-sizing 618 案严格 118/近似 350/不一致 150（oracle-pass 468→credible 467，退化 1）；css/css-contain 445 案严格 73/近似 273/不一致 99（oracle-pass 346→credible 324，退化 22）；css/css-gaps 583 案严格 91/近似 172/不一致 320（oracle-pass 263→credible 262，退化 1）；css/css-writing-modes 1170 案严格 516/近似 210/不一致 443（oracle-pass 726→credible 723，退化 3，缺 oracle 1）；css/css-fonts 389 案严格 108/近似 59/不一致 222（oracle-pass 167→credible 152，退化 15）；css/css-counter-styles 423 案严格 23/近似 287/不一致 113（oracle-pass 310→credible 252，退化 58）；css/css-view-transitions 335 案严格 16/近似 14/不一致 305（oracle-pass 30→credible 24，退化 6）；css/css-masking 421 案严格 48/近似 140/不一致 233（oracle-pass 188→credible 183，退化 5）；css/filter-effects 408 案严格 154/近似 121/不一致 133（oracle-pass 275→credible 265，退化 10）；css/css-anchor-position 248 案严格 14/近似 33/不一致 201（oracle-pass 47→credible 38，退化 9）；svg 1071 案严格 157/近似 452/不一致 397（oracle-pass 609→credible 582，退化 27，缺 oracle 65）；mathml 273 案严格 33/近似 102/不一致 138（oracle-pass 135→credible 103，退化 32）；css/CSS2 采集超时仅抓 1588 张未纳入诊断；R2 合成正/反例已验收（退化 pass 被近纯色排除、±1 噪声严格通过、0.13% 近似、2.08% 不一致，oracle-pass 4/5→credible 3/5）；全量 Chrome oracle 待跑；CI run 52352395904 六片绑定审计 complete/publishable=true、diagnostics=0，账本 22,964/14,088/1,324/8,012/5,684；其 aggregate 因辅助 JSON 误读失败已修（runner_result_files），4 个失败 testharness 分片已做资产/抓取/预算修复；CI run 52394493200 全部 136 分片成功、仅 aggregate 失败：六片审计 complete/publishable=true（账本 22,919/14,045/1,323/8,012/5,729；与上一 CI run 差异为环境波动），aggregate 因跨 pin 环比护栏误报 9 个 suite 回归失败，已修 `guard_against_previous` 在 `corpus_revs` 变化时跳过并补 self-test；修复后 run 52418743276 全部 137 jobs 131 success/6 skipped/0 failure，aggregate 成功回写 `coverage-2026-12-29` 到 main（提交 9c72bfd13）：all 2,032,856/2,289,151=88.80%，covered 86,220/129,898=66.38%，双排除 863,580/1,082,642=79.77%，html_dom_css 355,053/430,088=82.55%，conflict 576；六片审计 complete/publishable=true、diagnostics=0，账本 22,950/14,087/1,323/8,000/5,698；FR-8 子集三轮稳定性 noise_free=true（共享 232/新增 13/抖动 0） |

## 当前卡点

- M1/M3 语料锁与单轮桥接、R0 六片、R1 子集/多目录诊断、R2 合成正/反例、全量 FR-8 三轮配对及 CI 修复后发布复核已完成；剩余全量 Chrome 159 oracle 继续扩展与全量 flaky 根因定位，不能用同语料引擎差异冒充。

## 验证

- `bash tests/wpt-runner/scripts/verify-wpt-aligned-reconciliation.sh`（离线专项门禁：全部 self-test、版本锁/缓存摘要、drift-check、分片唯一/边界、本地 reftest 计划枚举守恒）
- `python3 tests/wpt-runner/scripts/wptfyi_aligned.py self-test`
- `python3 tests/wpt-runner/scripts/wptfyi_aligned.py verify-lock --cache tests/wpt-runner/wptfyi-cache`
- `python3 tests/wpt-runner/scripts/wptfyi_aligned.py drift-check --cache tests/wpt-runner/wptfyi-cache`
- `python3 tests/wpt-runner/scripts/wptfyi_integrity.py self-test`
- `python3 tests/wpt-runner/scripts/wptfyi_bridge.py self-test`
- `python3 tests/wpt-runner/scripts/wptfyi_reftest.py self-test`
- `python3 tests/wpt-runner/scripts/wptfyi_gap.py self-test`
