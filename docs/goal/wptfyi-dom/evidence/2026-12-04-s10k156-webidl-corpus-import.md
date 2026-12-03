# s10k156 · sanitizer-javascript-url 口径漂移定谳＋webidl 语料导入 42 键在账（2026-12-04）

上轮（s10k155 收账）将「sanitizer-javascript-url ~783」列为残缺口最大杠杆；本轮普查定谳该簇为**池地图口径漂移**（pin 口径内零缺口），并按池地图下一项完成 **webidl 语料导入**（runner 新域 `testharness-webidl`，42 键 / 442 子测 / 135P / 307F 首跑在账）。

## 1. sanitizer-javascript-url ~783＝revision 漂移，pin 口径零缺口

池地图 s10k151 期对账（11-27 期 in_file_gap「缺 1,292」同源）拿 **wpt.fyi 最新 aligned run**（rev `8becd6459e`，Chrome 783/1,334）对照 **pin `31597693` 语料**——上游在 pin 之后大幅扩测（master 版该文件 15,236 字节，testcases ~200+；pin 版 21 个 `#data` 块 × setHTML/parseHTML ＝ 42 子测）。本地 pin 版文件逐子测复跑**全绿**（s10k155 域 san 腿 42P/0F）＝**pin 口径内零缺口**。该 ~783 项从残缺口构成移除；WPT_REV bump（±5,854 漂移面）属周期级裁决（master.md 2026-11-27 裁决②），不在本流刀域。

同法待核：TT set-attributes ~1,000（疑同型漂移，下轮核对 pin 口径）。

## 2. webidl 语料导入

- **语料**：`fetch-webidl-subset.sh`（同 pin sparse blob:none 浅克隆先例）拉 `webidl/**`（55 文件）＋ `interfaces/webidl.idl`（idl_test(['webidl']) 的 IDL 清单；interfaces/ 域已有 dom/fullscreen/html.idl）。
- **runner 域**：`testharness-webidl`（testharness.rs `WEBIDL_SUBDIRS` 四平铺叶＋`run_webidl_cases`＋`webidl_case_skipped`＋main.rs cmd/分发）。通道＝`run_any_js_corpus_subdirs_with_helpers_variants` 开 `window_forms`（5 个 `.window.js` 源入账，键形 `.window.js`，对账映射 wpt.fyi `.window.html` 分母变体）。
- **依赖面核实**：本地 `resources/WebIDLParser.js`（125KB）/`idlharness.js`（146KB）/`webidl2/lib` **已在**（多域 skip 注释「build 期资产不存在」为补拉前历史）；`idl_test` 的 `/interfaces/webidl.idl` fetch 走 page fetch 静态文件通道（webgl idlharness 先例，testharness.rs:3356 注释）＝落盘即解析。
- **skip 谓词**：`support/` 资产、`allow-shared.https.html`（SecureContext）、含 `<iframe`（current-realm/has-instance 跨 realm 面）、`constructors.html`（**运行时动态建 iframe** `iframe.src="support/..."` 无字面 `<iframe`——内容判定挡不住，显式名点）。

## 3. 首跑基线（bin `39c1dabc…`＝HEAD a0f6fc159 修复域，无新码刀）

| 面 | 数 |
|---|---|
| 入账键 | **42**（25 .html＋12 .any.js window 腿＋5 .window.js）＝ fetch 55 − 资产 9 − skip 4 |
| 子测 | 442（135P / **307F** / 0T），零整页崩 |
| idlharness.any.js | 159 子测（11P/148F）——webidl.idl 两接口（DOMException/QuotaExceededError）全属性展开 |
| worker 腿 | 不接（8 源 `META: global=window,dedicatedworker` 分母 dedicatedworker 变体挂账；encoding `worker_variants` 先例可抄） |

**失败归簇**（307F 构成）：

| 簇 | F | 构成 |
|---|---|---|
| A. idlharness 接口面 | 198 | 属性描述符语义（`should not be enumerable/writable`——引擎接口对象 desc 非规范形）、常量 missing/非只读（INDEX_SIZE_ERR 族）、attribute getter 应 throw 不 throw（DOMException name/message）＋QuotaExceededError quota/requested 缺位＝**interface-objects 既有大域**，与 dom/idlharness existence 14F 挂账同族 |
| B. DOMException 行为 | 30 | stack accessor / is-error / custom-bindings / code 属性面 |
| C. legacy-platform-object 拦截 | 44 | [[Set]]/[[GetOwnProperty]] named/indexed 拦截语义（Set/GetOwnProperty/OwnPropertyKeys/DefineOwnProperty＋setter-argument/put-forwards/replaceable/sequence-conversion）＝宿主对象属性拦截域刀位 |
| D. cross-realm/原型 | 25 | global-object-implicit-this（含 cross-realm）、invalid-this-value、default-toJSON、global-immutable-prototype、class-string-iterator |
| 碎尾 | 10 | attributes-accessors 1／no-regexp 1／builtin-function 1／interface-prototype-ctor 1／window-named-properties 1／legacy-factor-subclass 1／is-error 1／allow-resizable 2／iterator-prototype 2 |

## 4. 验证与账面

- 质量门：`cargo fmt --all -- --check` 干净；`cargo clippy -p zero-wpt-runner` 零警告；`cargo test -p zero-wpt-runner` **329 passed / 0 failed**（同基线）。
- census（放大轨口径）：93,223 ＋ 135 ＝ **93,358，距 DC-3 校准线 ≥94,093 余 735**。
- 对账口径注记：wpt.fyi webidl 分母 786 含 worker 变体与 `.window.html` 键形；本刀 window 腿 42 键为其子集，完整分母对齐待 worker 腿接入后统一结算。

## 5. 挂账

- webidl worker 腿（8 源 dedicatedworker 分母 ≈300+ 子测）——encoding 通道 `worker_variants`＋`window_lane_by_meta` 先例可抄。
- 簇 A 198F 与 dom/idlharness existence 14F 同族＝interface-objects 属性描述符/常量规范形刀位（刀90-94 已在 dom 面收过同型面，webidl 面 DOMException/QuotaExceededError 需同法）。
- 簇 C 44F＝宿主对象 [[Set]]/[[GetOwnProperty]] 拦截语义独立刀位。
- TT set-attributes ~1,000 同法 pin 口径核对（下轮）。
- 沿承：`cargo test -p zero-engine --lib` E0308 ×4（part146 scratch，html 流收口项）；solodata rc=101 偶发 panic 观察项。

## 附：日志

`/tmp/s10k156-webidl-first.log`（首跑全量）。
