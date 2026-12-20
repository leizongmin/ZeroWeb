# DC-3 全量对账·分目录缺口项与导入覆盖对照（s10k120b，2026-12-01）

> 撞号消歧注记：s10k120 已由 writer 席占用（evidence/2026-12-01-s10k120-full-reconciliation-8leg-census.md，八腿实测＋红簇页级细分＋fold 基座考古，已随 ab370b0f7 入库）。本文件为核验方独立补充账：11-07 快照十目录对照、导入覆盖缺口项视角（红簇视角见 s10k120 主账）。八腿第一手数字两份逐数吻合。

## 执行

- bin `dc0df88205a60205c766441158b61e5b`＝HEAD `82b2bb6a9` 组合态（刀109' aacde74bc＋上游 html 刀106 1b340e651 并入；docs-only 补注提交前后 bin md5 恒等），发射器 `/tmp/k109-full-recon.sh`（md5 断言＋test-guard 1800s/腿），八腿串行 18:09:56Z–18:34:25Z 共 24.5min。
- 日志 `/tmp/k109full-leg-*.log`、run.log `_EXIT` 行在案。

## 实测八腿

| 腿 | P | F | T | 备注 |
|---|---:|---:|---:|---|
| dom | 60,217 | 2 | 3 | F＝keypress-dispatch-crash＋idlharness.any unscopables 双定谳红；60,217 含 dom/ 目录 60,168＋根页；较刀109' B 臂 60,419 −202＝探针行删除 −10＋巨页截断浮动 −192（Range-mutations 双页） |
| web-components | 17,562 | 898 | 20 | 含 custom-elements 3,343P/634F＋shadow-dom **13,620P**/196F＋the-template-element(html/) 599P/68F（main.rs:112 三目录） |
| testharness-shadow-dom（B6 池） | 13 | 88 | 0 | **渲染耦合补充池非全量 shadow-dom 腿**（仅 10 页，与 web-components 腿页零重叠 comm 实证） |
| quirks | 40 | 35 | 0 | 35F 集中 unitless-length excluded-properties 001/002/003（32 行）＋supports 2；上游 6,984 项仅产出 75 行＝页断言产出缺口（script-error 面） |
| domparsing | 1,337 | 198 | 1 | |
| domxpath | 26 | 100 | 1 | XPath 求值面近乎缺席 |
| sanitizer-api | 773 | 5 | 0 | 本地导入 28/50 页（11-07 分母 3,816 项） |
| trusted-types | 2,289 | 15 | 18 | |

八腿合计 P＝82,257（含 the-template 599＋B6 池 13）。

## 口径定谳（对照 11-07 快照 docs/compat/wptfyi/coverage-2026-11-07.md）

06 流十目录口径（扣 the-template 599，B6 池单列）：

| 目录 | 上游项 | 11-07 通过 | 本日实测 P | 缺口 |
|---|---:|---:|---:|---:|
| dom | 66,283 | 56,838 | 60,217 | 6,066（含未导入页 468/855＝55% 覆盖） |
| shadow-dom | 15,350 | 5,111 | 13,620 | 1,730（导入 211/383＝55% 覆盖） |
| custom-elements | 4,366 | 2,819 | 3,343 | 1,023 |
| quirks | 6,984 | 35 | 40 | **6,944（最大单簇，unitless-length CSS 域跨流）** |
| domparsing | 3,731 | 123 | 1,337 | 2,394 |
| domxpath | 1,167 | 21 | 26 | 1,141（引擎 XPath 求值面） |
| sanitizer-api | 3,816 | 0 | 773 | 3,043（导入 28/50 页） |
| trusted-types | 3,763 | 0 | 2,289 | 1,474 |
| xml＋webidl | 1,090 | 0 | 0（无语料无腿） | 1,090 |
| **合计** | **106,550** | **64,947** | **81,645**（含池 81,658） | **12,448** |

- 11-07 通过合计 56,838+5,111+2,819+35+123+21+0+0＝64,947 ✓＝DC-3 净增基线闭合。
- **DC-3 验收线 ≥94,093，现距 12,448**（此前 master.md 沿用的 fold 账本 87,650 为逐刀 REMOVED 累计窗口估计，与本实测差 ~6,005＝口径漂移定谳；后续以本表全量实测为准，fold 账本停用）。

## 缺口簇排序（可行动性）

1. **quirks 6,944**：unitless-length 上游 4,789 项（goal 文档点名），CSS 域与 03/rendering-compat 共享；本地 35F 全在此簇；页断言产出缺口需逐页核 script error。
2. **dom 未导入页**：468/855 页缺席，按 85.75% 基线通过率潜在 ~5,200 项。
3. **sanitizer-api 3,043**：本流域；导入 22 缺页＋真红仅 5F。
4. **domparsing 2,394**：198F 真 reds＋产出缺口。
5. **shadow-dom 1,730＋196F**：导入缺口＋slot/事件路径语义。
6. **trusted-types 1,474**：15F＋18T＋产出缺口。
7. **custom-elements 1,023**：634F 集中。
8. **webidl+xml 1,090**：语料全缺席，导入即可开测。
9. **domxpath 1,141**：引擎 XPath 表达式求值面（刀102' 只收接口面）。

## 判读纪律

- `testharness-shadow-dom` 名义陷阱：它是 shadow-dom-rendering goal 的 B6 渲染耦合补充池（10 页），全量 shadow-dom 语料在 `testharness-web-components`（三目录合一）。后续对账勿将 13P/88F 误读为 shadow-dom 全簇状态。
- 巨页截断浮动（Range-mutations dataChange/replaceData ±200）已三次复现（刀107'/109'/本跑），dom 目录缺口 6,066 含此噪声 ~400。

## 后续

按簇收敛从 quirks（先逐页定性 script error 面 vs CSS 域）与 dom/sanitizer 语料导入扩面（纯增益低风险）双线推进；engine 红面（domparsing 198F/shadow-dom 196F/custom-elements 634F）逐簇 probe 定谳。
