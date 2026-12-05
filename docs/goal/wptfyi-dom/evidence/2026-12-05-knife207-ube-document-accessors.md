# 刀 k207：UBE 文档级树访问器 detached 域真实现（2026-12-05）

## 目标

k203 挂账另刀：dom-tree-accessors-001 10F（shadow tree 内容不该从 owner document 访问器可见）。max簇收割（untriaged 52F 中最大单页）。

## 根因链（六探针二分）

- probe1（10 accessor 形态）：六集合 length=0（k140 空 HC 占位）、anchors/all=null（缺席）、getElementsByName 返 undefined（k122 路由 stub）、title=""（getter 盲）——**无一是泄漏，全是缺实现**；gETN 已 UBE 正确（len:1 全 'host'）。
- probe2（title 二分）：detached 文档动态建 title 全失明（innerHTML/DOM-API 两臂同空），主文档正常，shadow-only 无泄漏——与 shadow 无关。
- probe3（detached 树形）：`doc.head` 是创建期 R130 槽视图不随树变异（innerHTML 换头后仍指旧 head/旧空 title）；`documentElement.childNodes` 是活树。
- probe4（walk 复刻）：走查命中 title 但 textContent 读空；gETN twin 读到真值（'V1x'）——**同一元素双 wrapper**（视图身份分裂）。
- probe5（通道判读）：视图域 wrapper degenerate（tc=''／innerHTML undefined／setter 栈溢出），registry 域 wrapper 全活（tc/ih/fc 真）；`SAME=n`、无 `__zwHandle`。
- probe6（documentElement 锚）：该域 walk 同样盲文本；gEBI-found 宿主 attachShadow 形态视图域 childNodes 有 shadow 泄漏形态（body-attach 形态无——目标页集合面实证）。

## 刀面（2 文件）

- `crates/engine/src/js_dom_shim/part03.js` `_zwFindTitleElementUncached`：head 快道收窄主文档（`doc === globalThis.document`）；detached HTML 域改走 **registry 域**（`doc.getElementsByTagName('title')` 首个 HTML-ns 命中——文本活＋shadow 天然排除）；视图域 walk 留兜底。SVG-root 早退分支不动。
- `crates/engine/src/js_dom_shim/part17-html-idl.js` 尾块 k207（自包含，零跨单元裸名）：六集合真实现（images/embeds/plugins〔embed＋object 无 data，加载态 FIXME〕/forms/scripts/links〔link/a/area 有 href〕）＋anchors〔a/area 有 name〕＋all〔全元素；HTMLAllCollection 特形 [[IsHTMLDDA]] 纯 JS 不可表达挂账〕挂 Document.prototype；`_k207Walk`＝childNodes 树序走查自 documentElement（活树）＋depth 64 上限；集合＝k140 `__zwHC` 协议每读重走（rebuild live）；getElementsByName＝HTML-ns name 属性 identical＋`__zwNL` 印记（R198 NodeList instanceof）。主文档不经此（proxy trap 先行遮蔽，k140 同位次）。

## 验证（终版 bin `cf0e1f64a435d8037c8c830a20eb92f8`，电池 23:22–23:30 +08:00）

- dom-tree-accessors-001：4P/10F → **14P/0F**（+10）；dom-tree-accessors-002 3P/0F 恒等。
- UBE 目录 14 页 sweep：ownerdocument-001/002、selectors-api-001/002、shadow-root-001、test-005、window-named-properties-002/003 全绿恒等；test-007 1P/1F、test-011 0P/1F、window-named-properties-001 0P/1F 对 k206 battery **逐页恒等**（既有红，非本刀域）。
- title 族（testharness-html-semantics root）：title.text-01 1P/0F、title.text-03 11P/0F、title-multiple-elements 1P/0F——part03 快道收窄＋registry consult 两态均零漂移。
- 电池 wc：k206 17825P/432F/10T → k207 **17870P/422F/10T**；F∪T multiset comm **GONE=10 恰刀面键／NEWIN=0＝零 REG**；ΔP +45 闭合＝刀 +10＋gethtml +35（2973→3008 截断落位，F/T 0F/1T 恒等）＋opt-in 恒 110。
- **REG=0**；census **92,364＋10→92,374，距 DC-3 校准线 ≥94,093 余 1,719**。

## 挂账

- 视图域（R130 槽视图）文本子未物化（text child data 恒空）＝结构性（wrapper 双域身份分裂，未修源）。
- gEBI-found 宿主 attachShadow 形态视图域 childNodes shadow 泄漏形态（probe6 D2）——目标页 body-attach 形态无泄漏，未入语料红面，观察挂账。
- `all` 普通集合形态（HTMLAllCollection callable/falsy 特形未表达）；plugins object 加载态细分；多 title detached 树序（registry 序 vs 树序）。
- test-009 7F＝qSA 伪类/复合选择器域（T10-T16），另机制另刀。

探针 6 页停车 `/tmp/k207-parked/`。

## 质量门

本轮零 .rs 变更（part03/part17 均 .js）＝fmt/clippy 门不适用；shim 单文件 `node --check` 过（part17 944 行）。
