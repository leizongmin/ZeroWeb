# s10k105 · 刀92：XML face inherit 供值＋NNM length 出档——detached 巨厂 `_zwIdlOwnMask` 重指形扩展（v3 面）

- 日期：2026-11-30（本地）
- 执行体：k92 刀席（单执行体轮）
- 基线：刀91 已推态（HEAD be532a695；dom F=581/solo F=571/san 5F/tt 14F+18T/ref 725 全绿）
- 二进制：`target/release/zero-wpt-runner` md5 `a74942564f6e3d7800523d10d76d4bb8`（发射器内嵌 BIN_MD5 断言，v3 终面）
- 源码冻结：part03.js `304f5f79cd347fa6d45d7a6ce4284a0e`／part16-idl-proto.js `03650673cd98946b571981f568017f78`（发射日志 `/tmp/k92-launch.log` 双记录）

## 目标

刀91 收账挂账两案并一案：

1. **XML face inherit 线**（交接估 12 行、实测 57 行）：`implementation.createDocument`/
   `createElementNS`/`createProcessingInstruction`/`createComment` 等 detached 工厂产物
   字面量直挂接口成员（own 遮蔽）→ `assert_inherits` 两判定式
   （`!hasOwnProperty` ＋ `prop in`）判「property X found on object expected in prototype
   chain」，同刀87 四工厂形；doc 字面量缺 `baseURI`（deleg 缺槽返 undefined）与
   childNodes 非 live NodeList 印记（assert_type_is 面）。
2. **NNM length 写点**（刀90 挂账余项）：`NamedNodeMap.prototype.length` 仍在
   `_k89EnumFalse` 排除档（enumerable:false），idlharness 属性断言四件套不过。

## 刀面（两文件，+65/−1）

### part03.js（+57，五处编辑）

- doc 字面量 childNodes IIFE 补 `_a.__zwLiveNL = true` 印记；URL/documentURI 旁补
  `baseURI` getter（读 `doc._zwURL` 槽，异常/缺槽回落 `'about:blank'`，R360 同源）。
- `createElementNS` 内：baseURI getter defineProperty＋`e2.childNodes.__zwLiveNL` 印记；
  **工厂尾 `e2 = _zwIdlOwnMask(e2)` 重指形**（`_zwMEl` 共享厂不包——attached 主文档元素
  不经此厂，零外溢）。
- `createProcessingInstruction`（n7）：baseURI getter＋childNodes 印记＋
  `_zwMDefineSiblings` → **`n7 = _zwIdlOwnMask(n7)` → `_zwAttachCharacterDataMethods(n7)`**
  → setPrototypeOf → return。
- `createComment`（n8）：setPrototypeOf → **`n8 = _zwIdlOwnMask(n8)`** →
  `_zwAttachCharacterDataMethods(n8)` → return。
- doc 工厂 wiring 前：**`doc = _zwIdlOwnMask(doc)`**（doc 字面量闭包捕 `var doc`，重指后
  统一身份；constructor 惰性 getter 在此点之后 defineProperty → 不 mask，刀87 同排除面）。

### part16-idl-proto.js（+8/−1）

`_k89EnumFalse` 摘除 `NamedNodeMap`（剩 NodeList/HTMLCollection）＋刀92 注记。刀89 当时两
排除理由当前态均不成立：

- 「instanceof:false 修前保守」——实例读面永不达原型 getter：engine NNM 用 own 模板
  accessor（gOPD 命中即直答），JS `_attributesProxy` get trap 直答，两路径均短路原型；
- 「`.length =` 写点防误伤」——写点全谱审计零 `.length =` 落 NNM 槽面（刀91 158 站
  迁移底账复查）。

### 身份分裂两形（v1/v2 两轮电池证伪与修正）

- **v1（ADDED=188）**：先试 wire() 处 wrap——doc/comment/PI 字面量闭包（contains/
  containsPointers/cDP 捕 `n7`/`n8`/`doc` 局部变量）持 raw 值、树存对象为 proxy，双身份
  → Node-contains/cDP 族稳定红。修正＝工厂尾**重指形**（闭包经变量槽见 proxy），wire()
  还原 `return n`。
- **v2（ADDED=57）**：重指放在 `_zwAttachCharacterDataMethods(n)` 之后——attach 闭包捕
  **形参值**（raw），appendData/deleteData 族 mutation 通知以 raw 身份比对 Range 容器
  （proxy）→ 边界调整失同步，Range-deleteContents/extractContents cursor 10 行稳定红
  （「startOffset and endOffset must always be the same」）。修正＝重指提前到 attach
  之前（baseURI getter/印记/sibling getter 先落 own 表再 mask）。代价＝CD 方法落 mask
  表外不可继承判定，solo REMOVED 221→213（ADDED 仍 0）。

### NNM length 探针钉（probe pin 105-108 行）

升级形 `{ get, set: undefined, enumerable: true, configurable: true }`＋`get.name
=== 'get length'`；`d.get.call({})` THROW `Illegal invocation`（instanceof 守卫）——
do_interface_attribute_asserts 四断言全过。

## 判读（v3 终面，chain 全绿）

| 腿 | v3 | 基线 | comm |
|---|---|---|---|
| solo idlharness | 2311P/358F/0T | 571F | REMOVED=213/ADDED=0 |
| dom | 60,207P/368F/3T | 581F | REMOVED=213/ADDED=3 |
| san | 773P/5F/0T | 773P/5F | 恒等 |
| tt | 2290P/14F/18T | 2290P/14F/18T | F/T 双空恒等 |
| ref | 725/725 EXIT=0 | 725/725 | 恒等 |

- solo 571→358＝−213、dom 581→368＝−213，两域同幅闭合。
- dom ADDED=3＝dataChange/replaceData 页级行＋cross-origin-named-access 页级行，solo
  复跑均 0F＝电池墙钟振荡噪声（k87/k91 同族），不追。
- **ΔP 干净口径 +273**（双探针页剔除：基线侧 zz-k91realm-probe 21P、v3 侧
  zz-k92xml-probe 116P，判读后均已删/已不在语料）＝**靶域 +213 恰等 REMOVED**
  （idlharness.any +1／?exclude +122／?include +90）＋Range-mutations 双页 +60
  （replaceData +51/dataChange +9 已知截断带）。零未解释残差。
- 判读纪律再犯再改：tt 名册 comm 首比基线 tab 格 vs 提取保留 ` :: ` 格 → 32/32 全假对
  换，两侧归一 tab 后 REMOVED=0/ADDED=0（wptlog-grep-binary-false-green 同族）。
- 基线锚注记：dom 基线 log 用 `/tmp/k91-v4-leg-dom.log`（k91 v4 腿，P raw 59,839）——F
  名册 581 行已核与 k91 v5 终面同面，P 锚仅用于 ΔP 靶域闭合（靶域三页逐页对账不依赖
  全局 P 基线）；k91 evidence 的 dom P 59,422 为 v5 腿独立计数，含不同探针页/截断态，
  两者不矛盾。

## 探针面（zz-k92xml-probe.html，判读后已删，不入库）

- XML face own/in 矩阵：xmlDoc/element/xmlpi 13 属性 own=true/in=true；attr0/doctype/
  ctrlBody/ctrlDiv own=false/in=true（对照面不变）。
- XMLDoc/Element/PI/Attr instanceof 矩阵 8 接口全 1、Node.prototype.isPrototypeOf 全 1
  ——mask 后 branding/继承链零损。
- baseURI：xmlDoc/element/xmlpi own=false/in=true（getter 供值面）；newDocument 同。

## 守卫与发射

- 全部跑动经 `./target/test-guard --per-proc-mem 4 --total-mem 8`（solo 900s／ref
  1200s）。
- 电池 v3：22:40:22Z–22:56:54Z（16.5min，bin md5 断言发射器 `/tmp/k92-batt.sh`，日志
  `/tmp/k92-launch.log`）。
- 探针页 `tests/wpt-runner/wpt-data/dom/zz-k92xml-probe.html` gitignored 判读后删除。

## census

census fold **87,215＋213＝87,428，距 DC-3 ≥94,093 余 6,665**。

## 残面挂账

- attr0×11＋doctype×2（solo 残 13）：engine 供值面（非 own 遮蔽族），需 engine 侧
  Attr/DocumentType own 模板补 getter。
- NodeList/HTMLCollection length（`_k89EnumFalse` 余两员）：HC 原型 length/item/
  namedItem M3 已 e:true 先例，NodeList 待同形刀。
- Document-face contentType own（part06 createDocument post-wrap 加挂位）。
- 非 Node 接口面 ~486 行池（solo 358F 之外的 interface 物化缺口）＋too-few-args 族。
