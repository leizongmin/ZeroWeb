# DC-3 收官复核 · 新 pin 92cf24df3e 全口径重算＋zw-only 回账＋漂移面再审计（2026-12-10）

- 日期：2026-12-10（census 战役 15:43:58–16:27:35；审计定稿同日）
- goal 条款：「漂移面 5,854 项另报，收官统一升级 WPT_REV 后按新全量口径复核」——本文件闭合该复核挂账 ①②③。
- 对齐基：wpt.fyi aligned stable `4b24294e92` @ 2026-12-09（chrome 159.0.8154.59，与语料 pin k335 同窗）；universe＝DOM10 并集 2,127 文件 / 108,231 项（Chrome 105,937）。
- pin 树：GitHub Trees API `tree-old.json`（31597693）/ `tree-new.json`（92cf24df3e），零截断；计分逻辑 1:1 复用 `tests/wpt-runner/scripts/wptfyi_gap.py` 的 `build_universe` / `build_sliced_totals` / `resolve_to_universe` / `variant_candidates`（与 11-27 审计同套）。

## 1. 语料 vintage 勘误（重要事实修正）

- **刀k335（`72e8094be`，12-09）＝css 子树语料锁升级（75 个 css 目录），不涉 DOM 计分目录**。DC-3 收官 census（12-10 14:05–14:32，95,330P）发射时 `fetch-dom-subset.sh` / `fetch-sanitizer-tt-subset.sh` / `fetch-web-components-subset.sh` / `fetch-webidl-subset.sh` 四脚本仍钉旧 pin 31597693，GitHub blob-hash 逐目录审计证实 `wpt-data` 的 domparsing/sanitizer-api 全族 stale（domparsing/tentative/* 旧路径被跑到为直接证据，census 日志 1,178 行含 tentative）。收官证据 `2026-12-10-dc3-closure-nine-leg-census-95330.md` 中「语料基：pin 92cf24df3e…全部计分目录同窗升版」表述有误。
- **DC-3 越线判定不受影响**：冻结线 94,093 本就按旧 pin Chrome bound 99,690 推导，census 分子同为旧 pin 语料直测——分子/分母 vintage 同窗，95,330 ≥ 94,093 成立如旧。
- **修正动作**（本轮）：① 四 fetch 脚本 pin bump 31597693→92cf24df3e（commit `2e162038d`；gap-batch1 脚本 pin 属跨流共享面不动，挂账在册）；② 10 计分目录镜像同步至 92cf24df3e（`/tmp/dom-corpus-sync-92cf.sh`：sparse `blob:none` checkout + `rsync -a --delete`，上游 tentative→转正改名真正删旧，10 目录 diff=0/extra=0/miss=0）；③ 新语料九腿 census 重跑（§2）。

## 2. 新语料九腿 census（recalib 战役，bin `005f95b7`）

- bin：`cargo build --release --bin zero-wpt-runner` systemd scope 24G 冷建（`/tmp/recalib-rebuild.log`），**base `87bee8585`**；该基与现 HEAD `2e162038d` 的差异仅 engine 测试文件（`js_dom_bridge_tests*`，不入 release bin）＋css docs——runner 构建输入恒等，bin 绑 HEAD 内容成立（跨重建 bin md5 漂移在册，按构建输入绑定不按 md5 恒等）。
- 链：`/tmp/recalib-census-chain.sh` v3（sibling-wait 按 cwd 过滤；**domxpath 金丝雀先行** rc≥2 或 0Pass 即 ABORT；逐腿 bin md5 守卫＋尾复核）；**16:03 session 限流终止后 detached 链独立完跑 16:27:35**＝orphan 存活模式再次生效。
- 判读：`LC_ALL=C awk`；九腿日志零 zz-* 探针污染（双 sweep）。

| 腿 | 旧语料 census（12-10 14:05，旧 pin 内容） | 新语料 census（15:43，pin 92cf24df3e） | Δ 定性 |
|---|---|---|---|
| domxpath | 1,150P/0F/0T rc=0 | 1,153P/13F/0T rc=1 | 新增 3 测试页＋13F＝上游新断言面（evaluate-non-node-set-result-type 6F、fns-name-related 6F 等） |
| dom | 60,906P/2F/4T | 60,165P/594F/6T | 语料构成：上游 12-04→12-09 新增 dom 面（57 页 F 族 599F，含新 API 断言）；同 bin 同码，非引擎回退 |
| web-components | 21,467P/181F/7T | 21,930P/351F/10T | 新增 CE/reading-flow 面（72 页 249F 新脸＋P +463） |
| quirks | 6,389P/594F/0T | 6,389P/596F/0T | 恒 P；+2F＝值解析面微增（16 页 596F，跨流值面刀蓝图在册） |
| shadow-dom | 13P/88F/0T | 19P/82F/0T | +6P/−6F，构成微调 |
| domparsing | 1,286P/250F/1T | 1,863P/1,571F/5T | **tentative→转正全家入册＋新版断言面**（见 §3②） |
| sanitizer-api | 771P/3F/1T | 1,498P/556F/7T | 旧 pin 后 1,606 项 post_pin 面随镜像入册（40 页 563F） |
| trusted-types | 2,897P/3F/15T | 2,963P/21F/15T | +66P，新页少量红 |
| webidl | 451P/3F/0T | 451P/3F/0T | 逐字节恒等 |
| **合计** | **95,330P/1,124F/28T** | **96,431P/3,787F/44T** | ΔP +1,101；ΔF +2,663 全驻语料构成（同 bin 同码），分账纪律见共同计划 §双轨分账 |

- 口径注记：census 直测 96,431 含 runner 侧 zw_only 成分（56 文件/1,393P：dom variant 查询切片 690P、ref/iframe/part 载体页 371P、html 邻域 332P）；经 `resolve_to_universe` 归并 universe 的官方 coverage 语义分子＝**95,038P**（逐 zw 名求和）。两口径均在 §3① 中列报。

## 3. 复核挂账三项闭合

### ① 新 pin 全口径重算 → 新 94.39% 线

| 量 | 旧 pin 31597693 | 新 pin 92cf24df3e |
|---|---:|---:|
| in_pin（文件/项） | 1,663 / 100,802 | 2,064 / 106,901 |
| **Chrome in_pin bound** | 98,997（fresh 对齐重算） | **104,633** |
| post_pin（文件/项） | 464 / 7,429 | 63 / 1,330 |
| **94.39% 线**（floor，与 11-27 的 94,093 同取整法） | 93,453（fresh 对齐口径） | **98,758** |

- 11-27 冻结口径（bound 99,690 @对齐 `@a3830cd8f7`）不重算、不追溯；fresh 对齐旧 pin bound 98,997 与冻结值差 693＝两对齐窗间上游构成漂移（Chrome run 集不同），如实并列。
- **DC-3 判定仍以冻结线为准**：95,330 ≥ 94,093 ✓（vintage 同窗，§1）。
- **新全量口径现状**：census 直测 96,431＝新 bound 的 92.16%（universe 归并分子 95,038＝90.81%）；距新线 98,758 差 **2,327**（直测口径）。新线为下一周期收敛参考线，不构成对 DC-3 已获验收的追溯改判。

### ② zw-only 46 文件/1,359 项回账核销

- 11-27 审计发现的「已过未入账」面（tentative/ 转正改名失配，45 文件/2,404 项/Chrome 2,335）随镜像同步**全部入册计分**（in_pin@new），zw_only 计数由 v1 的 94 文件（含 stale tentative 双跑）降到 56 文件（1,393P，全为载体页/变体切片，见 §2 注记）——**回账完成**。
- 新语料实测（in-corpus 24 文件，其余 21 文件不在本流 fetch 子集）：**1,316P / 1,027F / 跑到 2,343 项**。11-27 的 1,359P 是旧 tentative 断言面；新版断言面大幅扩容（den 2,404），头部页：`positional-methods.html` 349P/131F（den 480）、`stream-html-sanitizer.html` 300P/38F（den 338）、`positional-methods-with-parser-options.html` 0P/284F（整页红，parser-options 通道未实现）、`stream-html-script-safe.html` 0P/36F、`stream-insertion-logic.html` 68P/85F（den 153）。逐文件全表 `audit-result-v2.json` → `promoted_tentative.rows`。
- 挂账重判结论：positional-methods 簇 4 页 815F／stream-* 簇 35 页 577F／innerhtml-mxss 30F——**下一周期 domparsing 收敛主 face**，替代旧挂账「domparsing 对账腿重锚」（本腿已锚）。

### ③ 漂移面 5,854 项新 pin 再审计

- 11-27 冻结漂移 5,854（对齐 `@a3830cd8f7`）→ fresh 对齐 `4b24294e92` 旧 pin post_pin 7,429：差 +1,575＝两对齐窗（11-25→12-09）上游新增文件入册（sanitizer-api/domparsing 为主），统计口径变化非引擎面。
- 四象限（同一 universe，新旧 pin 树互斥归并）：`in/in` 100,802＋`post/in` **6,099**（被新 pin 吸收，Chrome 5,636；含 promoted tentative 2,404＋pin 窗内新增 3,695）＋`in/post` 0（无反向迁出）＋`post/post` **1,330**（63 文件，Chrome 1,304）＝**新 pin 残余漂移**，恒等校验 `100,802+6,099+0+1,330=108,231` ✓。残余漂移单列，不并入任何验收线。

## 4. 下一周期 face（新语料 F 族地图，共 3,787F）

| 族 | 页数 | F+T | 头部 |
|---|---:|---:|---|
| domparsing/positional-methods 簇 | 4 | 815 | with-parser-options 整页 284F |
| domparsing/stream-* 簇 | 35 | 577 | stream-insertion-logic 85F、custom-element 50F |
| sanitizer-api | 40 | 563 | trustedhtml-unvetted-parser-options 140F+87F、sethtml-with-trustedtypes 102F |
| dom | 57 | 599 | 上游新 API 断言面 |
| quirks 值面（跨流 03/rendering-compat） | 16 | 596 | unitless/hashless 值解析容差 |
| custom-elements | 72 | 249 | 新 CE 面 |
| shadow-dom | 62 | 174 | 新 reading-flow/sanitizer 面 |
| domparsing/其他＋innerhtml-mxss | 20 | 184 | mxss 30F 恒值 |
| trusted-types＋webidl＋domxpath＋html 邻域 | 37 | 73 | domxpath 新增 13F（evaluate 结果类型/fns-name-related） |

- 距新线 gap 2,327＋F 族构成＝下一周期收敛蓝图；quirks 值面与 gap-batch1 pin 属跨流协作/共享面，归属既档。js_dom_bridge +8F bisect（他流）原样延续。

## 附：工件

- 审计：`/tmp/dc3-recalib/{audit.py(v1),audit-v2.py,tree-old.json,tree-new.json,audit-result.json(v1),audit-result-v2.json,fetch.log}`；v1 的 promoted zw=0＝census vintage 失配直接证据，v2 换新语料分子定稿。
- census：`/tmp/recalib-census-chain.sh`＋`evidence/recalib-{census,rebuild,testharness-*}.log`（本地存档）。
- 语料同步：`/tmp/dom-corpus-sync-92cf.sh`（sparse blob:none checkout＋rsync --delete 真镜像）。
- 判读提取一律 `LC_ALL=C awk`（grep 二进制坑在册）。
