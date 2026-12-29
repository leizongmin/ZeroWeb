# WPT reftest 同版本完整性与可信渲染专项

2026-12-29 · 执行中（R0 真实六片已完成：pinned 378208、28,648 case、六片与 runner 一致、绑定审计 complete/publishable=true；R1 Chrome 159 子集/多目录 oracle 已完成、R2 合成正/反例已验收、M3 旧/新 pin 单轮桥接完成；全量 Chrome oracle 与全量 FR-8 三轮待继续）。归属既有 [rendering-compat](rendering-compat.md)，共享 CI 与语料由 [WPT 同版本对账专项](../compat/wptfyi-aligned-reconciliation.md) 负责，不另起渲染引擎改造流。

## 现状

12-26 最近有效历史报告：覆盖 28,137 案，普通通过 22,331（79.37%），严格可信 13,777（48.96%），失败 5,806；1,330 个近纯色 Pass 待审（普通通过的子集，非独立加分）。12-27、12-28 A/B/C 无有效全量渲染结果，不得补填历史成绩。C [CI](https://github.com/leizongmin/ZeroWeb/actions/runs/52284683507/job/161706229978) 7200 秒超时，JSON 零字节。[ea6b4648](https://github.com/leizongmin/ZeroWeb/commit/ea6b4648cbd09b80f723f34d5dece480d9d9dbdb) 已新增稳定 FNV-1a case ID 六分片（单片记录 4,810 案、79.7 秒、3,849P/961F），不重复实现或从单片外推全量。

## 实施与验收

1. R0：复验现有六片，每片绑定同 SHA、runner、截图参数、独立计划；交集为空、并集覆盖计划、输出完整、无冲突才推广为有效基线。保留缺片、超时、失败和不支持的分类，补跑仅使用同一绑定计划。
2. R1：同步新 WPT manifest 的 reftest case URL、参考关系（match/mismatch）、query、fuzzy 元数据、字体、viewport、DPR、动画/异步截图时点和依赖。Chrome 对照以相同 revision、浏览器版本、平台与配置记录；规范要求的 test/reference 比较为主，Chrome screenshot oracle 为诊断附证，不能用 Chrome 像素代替规范预期。
3. R2：分别报告计划、实际、普通 Pass、严格可信 Pass、失败、缺跑、待审近纯色及误绿。保留既有严格判据，校验空白、近纯色、参考图与测试图都未渲染、错误模板及超时；同图不代表正确渲染。近纯色合法用例须经目标断言/渲染证据核实。保留截图、差异图、参考关系和实际配置，不扩大容差追求升分；用既有 oracle 与正/反例校验误绿与误红。
4. R3：优先领取 CSS align/grid、几何/滚动等与 CSS testharness 相互印证的剩余簇。已有 rendering-compat agent 负责布局/绘制改动；新专项只保证完整性、可信判定和差额分派。每批绑定旧新候选、保留常驻回归和相邻域基线。

完成条件：新 SHA 计划覆盖与六片证据完整；普通/严格/近纯色账本可复算，缺失不得计 Pass；与 HTML/DOM/CSS 子测独立报表。当前没有新运行数据，不调整既有 rendering-compat oracle 指标和验收线。

## 实施进度（2026-12-28）

- 2026-12-29：按用户决定将全部 WPT fetch/import pin 统一切到 Chrome aligned stable `378208ebc46feee452369329e2c06599f1d27ac8`（与 pinned reftest 同 SHA）；旧快照不改。
- 新增 `tests/wpt-runner/scripts/wptfyi_reftest.py`：独立枚举 pinned 语料 reftest case（skip list、render 面解锁、参考页排除、match/mismatch/about:blank/fuzzy/print）、FNV-1a 原始 case id 六片计划、每片 meta 绑定（源码/runner/语料/计划/CI run-job-attempt）及六片审计账本（普通/严格可信/近纯色/非严格/失败/缺失/计划外/重复）。`self-test` 通过；本地 `wpt-data` 六片计划计数与 runner `--case-shard N/6` 加载数逐一相同。
- `weekly.yml` reftest 作业生成同一计划并产出 meta；aggregate 在回写前审计六片，缺片/截断/空 JSON/绑定缺失或失配时产出诊断快照但不提交 main。完整 pinned 新 SHA 六片成绩以 CI 实际产物为准，不补填历史数字。
- 真实 pinned 六片历史产物审计：CI run 52319979916（head `ea6b4648`、语料 378208）六片并集 28,648，无重复/错片；普通通过 22,986、严格可信 14,101、近纯色 1,329、非严格 8,020、失败 5,662。该 run 无独立计划/meta，审计标记 `publishable=false`，不替代当前带计划的新基线；已触发 run 52340847483 产出计划/meta/审计。
- 2026-12-29 真实 R0：pinned 378208 语料 341 MB/75,792 文件；独立计划 28,648，六片 `[4810,4706,4728,4883,4749,4772]` 与 runner 完全一致；`audit --require-binding` complete/publishable=true、diagnostics=0；账本普通 23,089/严格 14,086/近纯色 1,284/非严格 8,178/失败 5,559。历史 run 52319979916 同语料账本 22,986/14,101/1,329/8,020/5,662 作为引擎差异对照，历史 run 无计划/meta 仍不可发布。
- 2026-12-29 同语料跨环境差异初算：run 52319979916（ea6b）→ 本地 b929 在 pinned 378208 上 `wptfyi_bridge.py` 分类 243 项（fail_to_pass 173 / pass_regression 70）；因 ea6b..b929 无 Rust/Cargo 变更，归为 CI/本地环境渲染波动而非引擎改进；仅单轮，未做三轮配对波动，不改验收线。
- 2026-12-29 真实 M3 旧/新 pin 桥接：旧 pin 315976 六片 26,324 case 审计 complete/publishable=true（普通 21,540/严格 13,392/近纯色 1,221/非严格 7,355/失败 4,784）；新 pin 378208 28,648（23,089/14,086/1,284/8,178/5,559）；`wptfyi_bridge.py` pin_delta 3,194（新增 2,544、删除 220、未验证改名 224、资源变化 63、fail→pass 71、pass→regression 72），engine_delta 0，默认 pin=new、旧验收保留。
- 2026-12-29 R2 既有 oracle 诊断（旧冻结语料）：css-grid 49 案，真通过 12/近似 21/不一致 16，检出 3 个近纯色退化可疑 pass；未改 oracle 指标/验收线，不等同 pinned 378208 或 Chrome 159 对照。
- 2026-12-29 R2 合成正/反例验收（本地 `/tmp/opencode/r2-oracle`）：5 案中空白退化 pass 被近纯色排除、精确匹配严格可信通过、单像素 ±1 噪声严格通过、0.13% 差异判近似、2.08% 差异判不一致；oracle-pass 4/5、退化可疑 1、credible 3/5、严格 3/5、近似 1/5、不一致 1/5。验证误绿排除与误红边界，阈值未改。
- 2026-12-29 R1 Chrome 159 子集诊断：同版本 Google Chrome 159.0.8154.112（Linux Debian 13、headless 800×600）+ pinned 378208；css/css-shapes 245 案，236 有 oracle、9 缺截图；严格真通过 8、近似 29、不一致 199，近纯色可疑 pass 0。仅子集诊断，不是全量基线/wpt.fyi run。
- 2026-12-29 R1 Chrome 159 扩展目录诊断（pinned 378208）：`css/css-tables` 181 案全有 oracle：oracle-pass 114/63.0%、退化 12、credible 102/56.4%、严格 19/10.5%、近似 95/52.5%、不一致 67；`css/css-position` 260 案：oracle-pass 172/66.2%、退化 7、credible 165/63.5%、严格 40/15.4%、近似 132/50.8%、不一致 88；`css/css-grid` 1861 案（1860 有 oracle）：oracle-pass 760/40.9%、退化 10、credible 750/40.3%、严格 172/9.2%、近似 588/31.6%、不一致 1100；`css/css-flexbox` 945 案（914 有 oracle）：oracle-pass 715/78.2%、退化 23、credible 692/75.7%、严格 152/16.6%、近似 563/61.6%、不一致 199；`css/css-backgrounds` 585 案（584 有 oracle）：oracle-pass 415/71.1%、退化 41、credible 374/64.0%、严格 233/39.9%、近似 182/31.2%、不一致 169；`css/css-transforms` 795 案：oracle-pass 637/80.1%、退化 47、credible 590/74.2%、严格 173/21.8%、近似 464/58.4%、不一致 158；`css/css-multicol` 472 案：oracle-pass 326/69.1%、退化 7、credible 319/67.6%、严格 76/16.1%、近似 250/53.0%、不一致 146；`css/css-images` 497 案：oracle-pass 301/60.6%、退化 12、credible 289/58.1%、严格 152/30.6%、近似 149/30.0%、不一致 196；`css/css-values` 228 案：oracle-pass 160/70.2%、退化 23、credible 137/60.1%、严格 50/21.9%、近似 110/48.2%、不一致 68；`css/css-ui` 945 案：oracle-pass 883/93.4%、退化 183、credible 700/74.1%、严格 142/15.0%、近似 741/78.4%、不一致 62。
- 2026-12-29 FR-8 子集三轮稳定性：`wptfyi_paired.py` old/new `css/css-shapes` 各三轮（旧 232/新 245），共享 232 全一致、arm_only 13、flaky 0、missing_round 0、confirmed 变化 0，noise_free=true；同二进制/子集，不冒充未来全量旧新引擎配对。
- 2026-12-29 FR-8 全量三轮配对：同一 release runner 对旧 pin 315976（26,324 案）/新 pin 378208（28,648 案）各 3 轮；旧普通通过 21,594/21,561/21,602、新 23,111/23,077/23,067；`noise_free=false`（flaky_old 73、flaky_new 66），confirmed_improvement 41、confirmed_regression 78、confirmed_status_change 0、missing_round 0、arm_only 3,212（new_only 2,768、old_only 444）、unchanged 25,622。摘要 `tests/wpt-runner/wptfyi-aligned/reftest-fr8-full-summary.json`；全量 flaky 需后续定位，confirmed 差异不作引擎改进。
- 2026-12-29 已取消阻塞的旧 run 52319979916/旧代码 run 52340847483，当前 main `ec6e2172b` weekly run 52352395904 已触发，六个 reftest 分片运行中。
- 2026-12-29 CI run 52352395904 六片真实审计：计划 28,648、complete/publishable=true、diagnostics=0，账本普通 22,964/严格 14,088/近纯色 1,324/非严格 8,012/失败 5,684；aggregate 因结果目录辅助 JSON 误读失败已修，service-workers/misc/ui-edit/test262-language-d 失败分别完成新 pin 资产清单、canvas 缺目录跳过、time_limit/超时提额；已触发修复后 run 52394493200。
- 2026-12-29 CI run 52394493200（head 7edf00754）六片 reftest 审计：计划 28,648、complete/publishable=true、diagnostics=0，账本普通 22,919/严格 14,045/近纯色 1,323/非严格 8,012/失败 5,729；与 run 52352395904 同源码差异归 CI 环境/渲染波动。该 run 最终 137 jobs 中 130 success/6 skipped/1 failure：136 个分片全部成功，仅 `wptfyi-coverage-aggregate` 因跨 pin 环比护栏误报 9 个 suite 回归失败；已修 `wptfyi_gap.py guard_against_previous` 在 `meta.corpus_revs` 变化时跳过并告警，补 self-test；artifact 双口径快照已核验（all 2,032,799/2,289,151 = 88.80%，双排除 863,523/1,082,642 = 79.76%，html_dom_css 355,002/430,089 = 82.54%，strict_subtest_comparison 不可用因 summary_v2 仅计数）。修复后 run 52418743276（head a66d7e8c9）全部 137 jobs 131 success/6 skipped/0 failure，aggregate 成功回写 `coverage-2026-12-29.json/.md` 到 main（提交 9c72bfd13）：all 2,032,856/2,289,151 = 88.80%，covered_files 86,220/129,898 = 66.38%，双排除 863,580/1,082,642 = 79.77%，html_dom_css 355,053/430,088 = 82.55%，conflict 576；六片 reftest 审计 complete/publishable=true、diagnostics=0，账本 22,950/14,087/1,323/8,000/5,698。
