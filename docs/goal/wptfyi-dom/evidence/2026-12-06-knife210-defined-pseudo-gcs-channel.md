# 刀k210 · `:defined` 伪类家族 29F 收编（Rust 单点求值器 + iframe gCS 文档作用域通道）

日期：2026-12-06 · 语料 pin `31597693` · 执行席 solo 收刀

## 刀面

custom-elements `:defined` 家族两页 29F：
`pseudo-class-defined.html` 15F ＋ `pseudo-class-defined-customized-builtins.html` 14F（基线 `/tmp/k210-baseline.log` 12P/29F）。

## 根因分解（修复前 29F）

- 15F gCS-only：`test_defined` 先断言 `matches` 再断言 `getComputedStyle(...).color`；iframe srcdoc 子文档无真实渲染树，k117i gCS 转发对字面量元素恒 `''` → matches 已对、gCS 全空。**gCS 通道是 census 收口的门**（matches-only 修复只迁移失败位置不消 F）。
- 3F page1 matches+gCS：SVG-ns 豁免缺失（`createElementNS(svg,'div')` 应恒 defined）＋升级走查 ×2（`Upgraded createElement('a-a')` define 后应翻 defined）。
- 6F page2 matches+gCS：is 值通道缺失（`createElement(tag,{is})` / `createElementNS(xhtml,tag,{is})` 的 customized built-in 候选语义）。
- 5F noBC 纯 matches：无 browsing context 文档（`document.implementation.createHTMLDocument` / createDocument）同语义。

## 刀体五面

1. **Rust 单点求值器**（`crates/dom/src/query.rs`）：`is_defined_element_state(&ElementData)`——非 HTML ns 恒 defined（SVG/MathML 不可 custom 化）；带 `is` 属性 → `(is, localName)` customized 表命中才 defined；autonomous 表命中 → defined；否则 `!is_valid_custom_element_name` 静态近似。registry 表经 `with_defined_tables`/`DEFINED_TABLES` thread_local 注入（守卫 Drop 复位，多 job 并发 thread_local 归属正确）。三调用面收编：`matches_full` Defined 臂、`document::element_matches_selector` 复评臂（改显式 Element 分支）、`style-system` matcher "defined" 臂（CSS cascade）。瞬时重放窗 ns 印记还原：`data-zw210ns` 属性仅在 `DEFINED_TABLES` 守卫活跃时读取（活文档不读页面可控属性；FIXME 序列化层携带 ns 后移除）。
2. **宿主 gCS 回调**（`crates/engine/src/js_dom_bridge/callbacks.rs`）：`__zw_iframe_computed_style(docHtml, sel, prop, tablesJson)`——serde_json 解析两表 → `with_defined_tables` 守卫 → 既有 `computed_style::computed_style_property`（parse → compute → find_by_selector → serialize）。文档作用域、瞬时、无缓存（FIXME: 缓存挂账）。
3. **JS M-world `:defined` 求值器 + matches 短路**（part03.js）：`_zwDocDefinedState`（ns 豁免 → is 值通道〔gate HTML ns〕→ autonomous 表 → `!_ce_validName`）＋ `_zwDocDefinedBareForm` 归一；matches 内短路门 `ownerDocument._zwDocDefinedRealm === true`（part06 createHTMLDocument ＋ part05 iframe 工厂印记）。`_zwCeDefTables()`（child_registry 遍历产 auto/custom 两表）。
4. **is 值印记**（part03/part05）：`createElement(NS)` 消费 `options.is` → `_zwCeIsVal` expando（真平台 is 值是内部状态非内容属性，`getAttribute('is') === null` 契约保持）；noBC 文档工厂同型。
5. **k122a 升级走查扩 customized 臂**（part03.js）：`options.extends` 小写随走查，候选 localName 匹配且 is 值（`_zwCeIsVal` 或属性回读）命中 → `_ceRunCtor`。

## 关键诊断（iframe gCS 通道两处返工）

- **双树缝位**（probe v3/v4 定谳）：M-world parser 元素祖先链 `DIV→BODY(_tree)→BODY(工厂视图)→HTML→#document`——R167/R220 双树两对象在 body 缝位串联；初版 selPath 爬链产 `html > body:nth-child(2) > body:nth-child(4) > div:nth-child(2)`（组合树不存在该形态 → find 落空 → `''`）。修复：爬链止于首个 body/head 祖先，锚定 R291 组合形前缀 `html > body`（或 head），段索引按元素自身树内计。
- **ns 丢失**（run1 残留 1F 定谳）：`createElementNS(svg,'a-a')` 得蓝（:not(:defined) 色）——R291 序列化不携带命名空间，重放后 a-a 落回 HTML ns 判 PCEN 合法 → 未定义。修复：walker 对非 HTML ns 元素瞬时 `data-zw210ns` 印记（恢复表与 is 印记分列——合并表会误删真实 `is` 属性），宿主重放窗守卫内读取。
- 判读探针页 `zz-k210-probe.html` 五色全对后删除（备份 `/tmp/k210-parked/`，探针不入库）。

## 验证

- 拼接序 node --check OK（part01→01b→02→03→04→05→06→01c）；`cargo check` 三 crate 过；`cargo fmt --all` 过。
- solo 两页（`make testharness-web-components FILTER=pseudo-class-defined`，guard `--per-proc-mem 4 --total-mem 8 --time-limit 1800`）：
  - 修复轮 run1：35P/6F（残 6F ＝ parser 元素 gCS `''` ×5 ＋ svg-aa 蓝色 ×1）；
  - run3（fmt 定版字节）：**41P/0F**，EXIT=0；
  - run4（fmt＋clippy 修正终版字节复绑）：**41P/0F**，EXIT=0。
- clippy（guard 包裹 `-p zero-dom -p zero-style-system -p zero-engine --all-targets -D warnings`）：首轮报 `manual_unwrap_or_default`（matcher/mod.rs:528 defined 臂），按建议改 `.unwrap_or_default()` 后 rc=0。

## 电池 REG 判读

基线 `/tmp/k209-battery-wc.log`（k209 收账后 398F/10T / 18427P）。电池 `/tmp/k210-battery.log`：**17773P/369F/11T**（01:23–01:33，同窗兄弟 clone k301 css 腿并发）。

- **F∪T multiset comm**（LC_ALL=C awk 提取；grep 对含 NUL 日志静默失效，全程 awk）：**GONE=29 恰刀面键**（两页 `:defined` 全部 29 行逐条命中）、**NEWIN=1**＝`shadow-dom/reference-target/tentative/property-reflection-imperative-setup.html` 整页 Timeout（基线该页 2910P 无超时）。
- **ΔP 闭合**（全电池仅 4 页 P 漂移）：gethtml −648（已知巨页截断噪声族，k209 窗 +651 同族反号）＋ reference-target −35（争抢窗墙钟截断尾部）＋ 刀面两页 +14/+15＝**刀 +29 恰**。其余 0 页漂移。
- **超时仲裁**：solo 复跑 property-reflection-imperative-setup → **2910P/0F/0T EXIT=0**（恰基线全量）＝争抢窗墙钟伪象非 REG。
- 终判：**零 REG**；`make` rc=1 仅基线红残留留痕。

## census

92,398 ＋ 29（两页 12P→41P）→ **92,427**，距 DC-3 线 ≥94,093 差 **1,666**。

## 挂账

- iframe gCS 缓存（每次属性读全量 parse+compute，语料页小无感； FIXME）
- resolver 伪元素第二参未透传（iframe 语料无读形）
- `:state()` 族 11F 沿承；per-realm registry new.target 反查沿承（本刀 per-doc registry 表已覆盖 `:defined` 面）
