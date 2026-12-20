# 刀 k206：shadowrootadoptedstylesheets 序列化发射＋克隆传输链装配（2026-12-05）

## 目标

k205 挂账：serialization 3F（序列化回写属性）＋clonenode 8F 中可修 5F（克隆树 DSR 重解析／getHTML 往返）。whatwg/html#12339 序形缺口的 shim 三发射面＋引擎 serializer 回写臂。

## 刀面（3 文件 12 编辑）

- `crates/engine/src/js_dom_bridge.rs` `shadow_root_entry_json`：解构元组扩 8 元，sr JSON 增 `"asas"` 键（工厂域带原值）——顺带闭合 k205 两臂不对称挂账。
- `crates/dom/src/serializer.rs` ShadowRoot 序列化臂：`shadowrootadoptedstylesheets` 原值回写（同 referenceTarget 序形；None 不回写，present-and-empty `=""`；`escape_html`）。
- `crates/engine/src/js_dom_shim/part05.js` 8 编辑：
  1. 新共享函数 `_zwSrasResolveSheets(rootHandle, sel, rawValue)`：null 守卫＋空白分割＋`__zw_importmap_resolve`＋`data:text/css,` decode→CSSStyleSheet 按 URL 缓存共享身份，装 `_zwShadowAdoptedByKey`；sel 非空才落 scope records；非 data: URL FIXME（现静默跳过）。
  2. hydrate meta 增 `asas`；3. hydrate 内联解析臂改调共享函数；4. `_zwResolveRoot180` registry 臂返回增 `asas`；5. `_zwGetHtmlImpl` pre 臂发射；6. `_zwSerNode180` mid 臂发射；7. `_zwCloneSrTemplatePrefix` 发射；8. `_zwAttachDeclarativeSRView`/`_zwBuildEchoSRViewFromTemplate`/`_zwTransferDeclarativeSR`/`_zwConsumeCloneEchoSR` asas 线程（transfer/echo 两臂带解析 try-catch）。

## 验证（终版 bin `d551ea5dd9704057ecce952ac3f28f8e`，电池 22:56–23:05 +08:00）

### 目标页（中间 bin `01d822b9` 首证 → 终版 bin 复证同值）

- serialization：1P/3F → **4P/0F**（+3）
- clonenode：3P/8F → **8P/3F**（+5；余 3F＝parked 面，见下）

### SRAS 族 10 页 sweep（终版 bin，全 0 REG）

basic 2P/0F、clonenode 8P/3F、document-parse-crash 0P/0F、idl-absent 2P/0F、idl-feature 1P/0F、idl-reflection 2P/0F、invalid-specifier 0P/2F（k205 在案 parked）、multiple 2P/0F、same-document 1P/0F、serialization 4P/0F。

### REG 四页（对 k205 battery 基线逐页恒等）

declarative-shadow-dom-attachment 654P/0F≡、Element-interface-attachShadow 4P/2F≡（既有红）、slotchange-event 32P/0F≡、gethtml 0F/1T≡（P 2324→2973＝solo/battery 页预算截断语境差，F/T 零漂移）。

### 电池（wc corpus，/tmp/k206-battery.sh 四门：bin md5＋特征串 ≥1＋探针停车＋flock）

- k205 基线 17146P/436F/10T → k206 **17825P/432F/10T**。
- F∪T multiset comm：**GONE=8** 恰为 SRAS ser 3＋clonenode 5 刀面键；**NEWIN=4** 全落 declarative-shadow-dom-opt-in.html（iframe／iframe no sandbox／DOMParser／document.write）＝**k203 基线既有红**：k205 电池 110P→88P 前移截断未发射的同一 4 键本轮 88P→110P 反向摆动回显，判读伪影不入账（与 k205「前移截断 4F」同键同机制反向）。
- ΔP +679 算术闭合 ＝ 刀 +8 ＋ gethtml +649（截断落位）＋ opt-in +22（同上）。ΔF −4 ＝ 刀 −8 ＋ opt-in +4。
- **REG=0**；census **92,356＋8→92,364，距 DC-3 校准线 ≥94,093 余 1,729**。

### 发射门事故记录

首射 `BIN-LACKS-KNIFE` 退出：门断言写死 `grep -ac | grep -q '^1$'`，而 `_zwSrasResolveSheets` 在 bin 命中 5 行（定义＋4 调用点）——门误非 bin 缺刀，改 `'^[1-9]'` 后过。

## parked 面（不入本刀，挂账）

- **Face C** 克隆树样式（clonenode「Adopted stylesheets … style the cloned tree」1F）：engine anchor `collect_shadow_scoped_sheets` 以 sel 键 `find_by_selector` 首匹配（原宿主优先于克隆件），gCS 路径无 handle→NodeId 映射可用（handles 表只在 apply_dom_mutations_full 域存活）——结构性，需持久 handle 映射穿 gCS。
- **Face D** importNode 跨文档（2F）：iframe 文档 DSR 在父语境无 JS 视图 shadowRoot（probe1 `srcLen=noSR`；import-map 隔离本身已证正确 `resIframeOnly=miss`）——跨文档语境集成为结构性刀。
- 非 data: URL 装表需异步 fetch（`_zwSrasResolveSheets` FIXME，现静默跳过）＝invalid-specifier 2F 保持。

探针 zz-k206-probe1.html 停车 `/tmp/k206-parked/`（电池 PROBE-NOT-PARKED 门）。

## 质量门

fmt `--all --check` 零 diff；clippy `-p zero-dom -p zero-engine` release 净（29.39s）。
