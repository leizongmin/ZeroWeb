# 刀k210b · quirks 重放通道模式推导（quirks 腿回退修复）

- 日期：2026-12-10
- 基线：HEAD `6ac408a7a`（上轮 s995 收账后）；判读 bin `084e2780`（本日 13:13 构建）／canonical-cmd 重建 bin `65f9e810`（`cargo build --release --bin zero-wpt-runner`，判读后重建）——两 bin 全量 quirks 页级 diff 唯已删探针页（6F）＝行为恒等（重建 bin 全量复跑 6,389P/594F，`/tmp/k210b-slice-cmdy.log`；P 与 `084e2780` 面精确恒等，F −6 恰探针页），md5 差异为构建命令面无行为后果；本刀提交面以 `65f9e810` 为终字锚
- 前序：本刀工作面由上会话（10:02-12:24 孤儿轮）遗留 staged WIP 接续完成，/tmp 工件（k210q/k210b probe、bisect 脚本）为上会话取证；A/B 判读数全部为本轮自建 bin 亲跑

## 根因

k210（12-06）引入的 M-world iframe 文档 gCS 重放通道（`__zw_iframe_computed_style`）把 shim 序列化文档 HTML 交给宿主 `parse_html` 重放解析——`parse_html` builder 恒 `NoQuirks`（`crates/dom/src/parser.rs` builder 默认，解析管线不推导），重放侧文档模式与 live 文档真实模式（写入流 DOCTYPE 推导）脱钩。quirks 语料（unitless-length/hashless-hex-color 六 mode 页）经 `test-ref-iframe.js` open/write/close 写 iframe 初始文档（nq/limited 页写入流含 DOCTYPE），重放恒 NoQuirks 使 nq/limited 页差分断言（拒收 unitless/hashless 形）塌到 quirks 接受行为。

## 刀面（4 文件 + 新模块）

1. `crates/dom/src/document/quirks.rs`（新，~338 行）：spec initial insertion mode doctype 判定表 → `quirks_mode_from_markup(markup)`（Quirky public 前缀/精确表＋quirky system 表＋limited-quirks XHTML 前缀表＋HTML4 transitional system 有无分支；空流=about:blank 语义 NoQuirks；首段注释跳过；畸形收口 Quirks）。19 单测覆盖判定表全族。
2. `crates/dom/src/document/mod.rs`：`mod quirks;` + `pub use quirks_mode_from_markup`。
3. `crates/engine/src/js_dom_bridge/computed_style.rs`：`computed_style_property_with_mode(html, sel, prop, markup)`——同管线，解析后按 markup 推导并 `set_quirks_mode`。4 宿主端钉测（quirks unitless 收编 1px／no-quirks 拒收 3px／limited 拒收 3px／空 markup 3px）。
4. `crates/engine/src/js_dom_bridge/callbacks.rs`：`__zw_iframe_computed_style` 第 5 参 `markup` 分派（`args.len() >= 5` 走 with_mode；旧 4 参 shim 不传——无旗标路径行为不变）。
5. `crates/engine/src/js_dom_shim/part05.js`：k210 臂 `_k210markup = _zwMarkup || _zwWriteStreamAll || ''`（k121 close() 全量重建含 DOCTYPE 的写入流 / write() 逐次累积流；序列化 `_k210html` 是 R291 合成组合恒无 doctype，模式只能取自源流）。

## 判读（本轮亲跑，test-guard 包裹）

### A/B unitless 切片（testharness-quirks FILTER=unitless-length）

| 面 | bin | P | F | 分页 F |
|---|---|---|---|---|
| HEAD（stash WIP 后 clean rebuild） | fresh | 3,621 | 1,198 | nq 415／limited 415／quirks 337／excluded 31 |
| k210b | `084e2780` | 4,377 | 442 | nq 37／limited 37／quirks 337／excluded 31 |

**净 +756**（nq/limited 各 −378）；复跑重建 bin 逐字节同数（4,377/442）。修复机制方向与分页指纹吻合：nq/limited 页从「unitless 误接受」翻回拒收（assert 从 `expected "3px" but got "1px"` 形转绿），quirks 页 P/F 逐字节不动（写入流无 DOCTYPE → 推导 Quirks，与误接受面同形）。

**被推字节终基复验**（14:04，核验席）：提交经 rebase 至 `a59f16358`（基 `6dc27b49e`，上游刀k271 PromiseRejectionEvent 构造器并入 part05.js 三方合并＝blob `cea9284e`，k336 face2e/k337 animation 同窗并入；本刀 5 文件 blob 与判读域恒等）——当前 HEAD 重建 bin `88c52373`（product-version 构建时间戳嵌入＝跨重建 md5 不可复现为设计内现象，同源行为绑定靠输出对账）重跑切片：**P/F 4,377/442 且全日志 md5 `98a9098d` 与判读臂 `084e2780` 臂日志逐字节恒等**＝判读数对被推字节零漂移成立（k271/k336/k337 并入对 quirks 切片零效应直证）。

### 全量 quirks 语料（testharness-quirks 全目录）

HEAD 面（`/tmp/k210-quirks-full.log`，上会话 11:05；本轮分页提取复核同形）→ k210b（`/tmp/k210b-quirks-full-now.log`）：**P 5,525 → 6,389，F 1,458 → 600**。分页 diff（P/F 计数键级）**唯五页**：unitless nq/limited 各 415F→37F（P 1,166→1,544，+378×2）、hashless nq/limited 各 56F→2F（P 628→682，+54×2）、zz-k210-gcs 探针页 +6F（判读后删除）；**quirks 两页（unitless 1,253P/337F、hashless 625P/67F）与全部其余页 P/F 逐字节不动＝零旁证漂移**。hashless nq/limited +108 与 unitless +756 合计 **净 +864**。

### 回归面（电池）

wc 电池（testharness-web-components，k247 armC 锚 21,581P/179F/7T·368 页）＝k210b **21,467P/181F/7T**；clean-HEAD 复跑臂（stash WIP→重建 bin `4dec7e0f`，13:40-13:48）＝**21,467P/181F/7T——P/F/T 三重集逐行恒等（Pass 21,467 行／Fail 181 行／Timeout 7 页 diff 全空）**＝k210b 对 wc 电池零行为面（REG=0 直证）；ΔP −114/+2F vs k247 锚在 clean HEAD 上同等存在＝全归 12-07→12-10 intervening 217 commits 窗（含刀k335 css 语料 pin bump 2026-08-12→2026-12-04），具体肇事 commit 未 bisect、跨流归属不扩。gethtml 6,908P 与锚精确同值；181F 全驻 shadow-dom/template 老家族，零 quirks 重放通道消费页。

dom 电池（testharness-dom，dom-g5 锚 61,033P/3F/4T·388 页）＝k210b **60,945P/2F/5T**（rc=1）＝**REG=0**，三差全部落已记档 wobble 族（逐行实测）：

- **F 2 行**＝`keypress-dispatch-crash`＋`idlharness.any @@unscopables` 两定谳红（master.md 散单面在册）；锚 3F 第三行＝散单六页 1F-each wobble 族（EventListenerOptions-capture/Document-URL/remove-and-adopt-thcrash/click-on-absolute-pseudo/no-focus-events-at-clicking）当日红样本轮间翻转（族在册非 REG；亦不排除 k210b 对 k210 期误模式重放受累页的正向治愈，锚未逐行记档，两归因皆非回退）。
- **T 5 页**＝{event-disabled-dynamic、cross-origin-named-access、Range-mutations-replaceData、Range-mutations-dataChange}（与锚 T=4 推定集一致——锚未逐页记档，由 k247 页差两治愈＋本轮 T 集消去推定）＋`interface-objects` 整页 wobble 回潮：本轮 **23P+1T**（实测），与 k247 dom-base wobble 态精确同形，锚 dom-g5 为 23P/0T 治愈态（k247 evidence 在册）——**ΔP=0，仅 T +1**（k247 evidence 记档「既有整页 Timeout wobble 族，solo 不复现，非 REG」）。零新 T 页。
- **ΔP −88** 落 Range-mutations 截断深度抖动带：本轮 dataChange 1,078P+1T／replaceData 1,050P+1T（部分完成截断深度逐轮摆动 ±150-370 在案，k247 轮同两页 +367/+354 同族），−88 远在带内。

## 残面（不入本刀账，另列）

k125（12-02）六 mode 页 0F 锚 vs 本刀后 442F，残 411F 全部驻 CSS 值解析面：

- `calc(1)` 族（nq/limited 各 37F＋quirks 页 37F）：unitless 数进 calc 须全模式无效（quirks 容差不入 calc）——现误接受。
- `calc(2 * 2px)` 族（shorthand/border-spacing/vertical-align 臂）：合法 calc 误拒（typed arithmetic 未入部分臂）。
- `\31 ` 转义数字族（quirks 页 ~230F）：转义 ident 误按 unitless 数字接受——quirks 容差须要求 number token 本体。
- shorthand quirks 展开族（`margin:1`/`padding:1`/`border-width:1`/`background-position:1`，quirks 页 ~60F）：`expand_shorthands` 严格 `parse_length` 校验处丢弃，quirks 旗标未进简写臂。
- `vertical-align: 1`（quirks 页 6F）：长手 quirks 臂缺。
- excluded-properties 31F（outline-width 等）＝k125 期既有红（绿 bisect 步 F=31 恰同值），非本窗回退。

## 验证

- `cargo fmt --all -- --check` 零 diff（quirks.rs collapsible_if/question_mark 三处 clippy 修复后复过）。
- `cargo clippy -p zero-dom -p zero-engine --all-targets -D warnings` rc=0。
- 单测 23/23（zero-dom quirks 19＋zero-engine quirks_mode_gcs_tests 4）。
- 探针页 `tests/wpt-runner/wpt-data/quirks/zz-k210-gcs.html`（上会话遗留，三 mode iframe 兼容信息泄露形）：k210b 面 6F 全为探针泄值断言（quirks test 臂 shorthand `border-width:1` 3px＝残面简写臂指纹），判读后删除不入库。
