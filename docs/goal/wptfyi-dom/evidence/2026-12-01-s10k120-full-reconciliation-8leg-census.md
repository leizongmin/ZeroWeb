# s10k120 · DC-3 全量对账八腿实测快照（2026-12-01）

## 运行锚

- HEAD `82b2bb6a9`（刀109' 收账补注后，码态=aacde74bc 刀109' 四刀面）；bin md5 `dc0df88205a60205c766441158b61e5b`（发射器内嵌断言，构建前后恒等——docs-only 补注无码变；组合态含上游 1b340e651 html 刀106 码改动）
- 发射器 /tmp/k109-full-recon.sh，八腿串行 test-guard（--per-proc-mem 4 --total-mem 8 --time-limit 1800），02:09:56Z→02:34:25Z 共 24.5min，日志 /tmp/k109full-leg-*.log
- 语料 pin 31597693 口径；webidl/ xml/ 两目录本地无语料（runner 无该两目录套件，历史口径 8 目录）

## 八腿实测

| 腿 | Pass | Fail | Timeout |
|---|---:|---:|---:|
| dom | 60,217 | 2 | 3 |
| shadow-dom（45 号渲染池 testharness 子面，10 页） | 13 | 88 | 0 |
| web-components（custom-elements 3,989＋shadow-dom 13,824＋html template 667） | 17,562 | 898 | 20 |
| quirks | 40 | 35 | 0 |
| domparsing | 1,337 | 198 | 1 |
| domxpath | 26 | 100 | 1 |
| sanitizer-api | 773 | 5 | 0 |
| trusted-types | 2,289 | 15 | 18 |
| **合计** | **82,257** | **1,341** | **43** |

**距 DC-3 校准线 ≥94,093 余 11,836**（实测口径）。

## 口径分裂警示（fold 账本 vs 实测）

fold 账本链 87,646（刀94 快照）→+4 订正=87,650 与本轮实测 82,257 差 **5,393**。fold 基座可溯至刀78 时代（11-29）「84,781 维持」值，其腿构成未再实测复核；链上逐刀只累加电池窗口 REMOVED 方向增益。**两口径并存，DC-3 收官对账以本轮八腿实测快照为权威基线**；fold 基座考古（84,781 的腿清单）留后续专项，不阻塞推进。

## 缺口簇分布（收敛排序输入）

- **web-components 898F**（最大绝对簇）：ElementInternals-setFormValue 55／AriaMixin string+element 40+16／reflect-html-for 38／Document-createElement 25／upgrading 20／:defined 19+14／untriaged upper-boundary-encapsulation 18+14／scoped-registry 18／builtin-coverage 18
- **domparsing 198F**：stream 族 44（tentative 流式解析面）／innerhtml-mxss 30／XMLSerializer 24／parsererror 族 19
- **domxpath 100F**（通过率 20.8% 重灾区）：resolver 族 16+／text-html-elements 8／fn-id 8／booleans 7，散页非单巨簇
- **45 号渲染池 88F**：elementFromPoint 41／offsetParent 18／caretPositionFromPoint 14 等——渲染域协作面（rendering-compat 流域）
- **quirks 35F**：unitless-length excluded-properties 23+8+1（CSS 域协作面）／supports 2
- **dom 2F**：keypress-dispatch-crash＋idlharness.any unscopables——均刀108'v 已定谳接受（createEvent 'KeyboardEvents' 表外复数形 spec 合规抛；零子测 script-error 页 census 零权重）
- **sanitizer 5F／trusted-types 15F**：小簇维持（TT 内 1 行跨流挂账不变）

## 已澄清面（避免后续轮误判）

- shadow-dom 语义面**已在 web-components 腿覆盖**（fetch-web-components-subset.sh：declarative/reference-target/untriaged/shadowrootadoptedstylesheets 入池，渲染级归 45 号）——shadow-dom 腿 13P 是 45 号池 testharness 子面事实，非语料缺失假败
- reference-target（立项时点名的 6,233 项缺口簇）实测 **8,742P/34F**——已被前期修复大量解锁，残 34F 为小簇
- domxpath/domparsing/quirks 三目录语料在 pin 内（35/62/68 html），runner 套件通道齐全
