# 刀k363 · scoped registry 序列化边界（HTML 面）——双身份面分裂＋contents 域标记双根因收口（2026-12-13）

- 刀面：scoped registry 序列化双页 **35F → 0F**——page1 `xml-serialization` 15P/11F→**26P/0F**（r5，11 XML serialization 簇＋15 XMLSerializer 簇全绿）；page2 `scoped-custom-element-registry-serialization` 14P/11F→**25P/0F**（r3）。solo 复验恒等：page1 r6 26P/0F 行集与 r5 逐行 comm 空；page2 r3 25 行名册 uniq 全 1。
- 刀体（`part02.js`/`part03.js`/`part04.js`，前席落 XML/解析臂，本席收 HTML 发射臂＋双根因修复）：
  1. **page1 XML 面**（前席）：`part02` XML 发射臂（`ns === XHTML` 且 trap-world 且非 authored 且非 global 且 own≠ctx → xmlns 后 content attributes 前 ` customelementregistry=""`）＋`_zwK363XmlSeedMutTree` 种子臂（r5 26P/0F 验证）。
  2. **page2 HTML 面**（本席）：`part04` handle outerHTML getter（inner/getHTML/shadow innerHTML 子元素递归唯一 detached 标签发射点）content attributes 前合成 `customelementregistry=""`——发射门＝own 非 undefined 且非 global 且 ≠ ctx 且无 authored 同名属性且 HTML ns；合成不驻 live 属性面（hasAttribute 恒 false），authored 属性透传幂等。sel 挂载域走 Rust 序列化器（corpus 无钉面，FIXME 注记）。
  3. **双身份面分裂修复**：外来 ns 产物经 createElementNS 工厂尾 mask（`_zwIdlMaskRev`），WeakMap 槽有 mask/raw 两身份面——`_wcRebuildAsHandle` ctx 块 set 在 mask 面、解析器 unwrap 落 raw 面读刀⑧ plain 印 → ctx 域静默失效（probe zz-k363d D2 TRACEsvg `slot=hit/hstamp=NULL` 实证）。修复＝ctx 块 raw 面（`_zwCeUnwrapIdl(el)`）补写同值（HTML ns 双面同 identity，ctl 零 delta）。
  4. **contents 域标记修复**：嵌套 template 视图子 parentNode 不回链模板 proxy（pn=null，probe zz-k363c C1 实证 own=null/ctx=global 分裂误发射）→ kids 循环 `_k122cIsTpl` 时逐子盖 `_zwCeNoBc` 印（克隆/adopt 重建同递归自动继承），`__zwCeSerializationContextOf` 分离臂 `_zwCeNoBc===true → null` 早退。
- 探针谱系：zz-k363-probe{,2,3}（前席）→ zz-k363b/c（本席 C1 嵌套模板/C2 单模板/C3 svg null 容器 dump）→ zz-k363d（D1 ctrl append/D2 svg reparse+TRACE/D3 模板 NoBc）→ d4 修复后全绿验证（D2 `getter=null own=null ctx=null`＋`slot=NULLMARK` raw 面翻面；D3 `noBc=true own=null`；D1 ctrl 恒等）。探针页设计恒 F，发射电池前已双 sweep（6 页移出语料记账）。

## 1. 根因

### 1.1 双身份面分裂（本刀核心发现）

外来 ns 元素经 createElementNS 工厂尾 mask（`_zwIdlMaskRev`），WeakMap 键控 registry 槽有 mask/raw 两个身份面、`__zwHandle` 共享——刀⑧ createElementNS plain 臂把文档默认印在 raw 面，`_wcRebuildAsHandle` ctx 块印在 mask 面，解析器入口 `_zwCeUnwrapIdl` 落 raw 面读到刀⑧印 → ctx 域静默失效（probe zz-k363d D2 TRACEsvg `slot=hit/hstamp=NULL` 双面分裂实证）。修复＝ctx 块 raw 面补写（`_zwCeUnwrapIdl(el)`）。

### 1.2 contents 域标记缺失

嵌套 template 视图子 parentNode 不回链模板 proxy（pn=null，probe zz-k363c C1 实证 own=null/ctx=global 分裂误发射边界属性）→ kids 循环 `_k122cIsTpl` 逐子盖 `_zwCeNoBc` 印（克隆/adopt 重建同递归自动继承），`__zwCeSerializationContextOf` 分离臂 NoBc 早退。

### 1.3 r1 电池暴露的三个次生根因（r2 修复）

- **tokenizer 丢注释**（dp 腿 3×P→F）：XML tokenizer `<!--` 分支只跳过不建节点（刀126 只修 `-->` 定界），种子树丢注释 → `documentElement.firstChild` null（DOMParser-parseFromString-xml-empty-nodes 三 mime「empty comment node」）。修复＝注释建 `_zwXmlNode(8,'#comment')` 入树（part02 Fix B1）。
- **seed 臂绕过读面 rewire**（dp 腿 5×P→F）：`_zwParseEl._ensureMutTree` lazy build 后半段（k361 章＋刀116' ns 链补印＋读面 rewire：innerHTML/outerHTML/textContent/getAttribute/hasAttribute/attributes 全 defineProperty 到 live 树）是 mutation-序列化一致性的承重段；seed 臂直设 `_mtree` 绕过 → `attributes` 读面落回原型扁平快照旧值、setAttributeNS 写 MEl 记录序列化不可见（XMLSerializer-serializeToString parse→setAttributeNS→serialize 5 案全簇）。修复＝剥离共享 adopt 段 `_zwParseElAdoptMTree`（globalThis 出口），lazy build 与 seed 臂同走（part02 Fix B2）。
- **双面重钉不对称（Fix A1，不充分）→ contents 域印缺失＋同文档旗误判（Fix A2，真根因）**（wc 腿 2×P→F）：解析期 ctx 块 raw 补写后，插入重钉只写 mask 面 slot＋共享 handle 键——A1（两重钉点 unwrap 补写 raw 槽同值）r2 wc 腿面与 r1 逐字节恒等（22028P/258F/10T、同 2 newF）＝证伪「raw 構残留值反超」单机制。真根因（probe zz-k363e PROBE2 实证 `preReg=null postReg=null outerNoBc=false outerDocMain=true`）：① part04 innerHTML 物化臂 TEMPLATE 容器顶层产物（`_wcRebuildAsHandle(_ihMk, _ZW_CE_NULL_REG)`）不带 `_zwCeNoBc` 域印——part03 递归臂 38141 只盖重建源本身为 template 的嵌套子，顶层产物 rebuild 源是普通元素＝域印缺失；② handle 产物 ownerDocument 走 shim 捷径恒主文档（PROBE2 `outerDocMain=true`），part05 `_k363sd` 族同文档旗（`ownerDocument === globalThis.document`）据此判 true → `_zwCeAdoptStampSubtree` 守卫 `!(_ownNull && _sameDocInsert)` 整段跳过重钉 → null own 槽粘滞。spec：contents owner document 无 browsing context，插入任何 BC 文档即 concept-node-adopt 文档变更。修复 A2＝①物化臂 `_k8IsTpl` 同门盖 `_ihMw._zwCeNoBc`（part04）；②四处旗运算补 `&& X._zwCeNoBc !== true`（part05 `_k363sd` R4600 展平臂／`_k363sdA` 尾部走查／`_k363sd237` SR 视图插入；part03 `_k363sdV` view append）。

### 1.4 遗留面（1 newF，架构级，不属本刀修复域）

scoped-registry-append「Null registry element should gain effective global registry of scoped registry from its parent upon adoption.」——probe zz-k363e PROBE1 实证两层：① `sr.querySelector('x-foo').appendChild(nf2)` 落 m-world 产物（`[object Element]`，非 handle）＝通用原型 append 不回链（刀123 探针 L5 已知）；② 嵌套查询 `x.querySelector('new-foo')` 走 R158 wrapper 重建路径产 `_zwParseEl` 产物（`nqProto=_zwParseEl nqSame=false`），源元素（显式 null option 槽）身份/槽不随重建传递 → 读值落 SR initialize 域（`nqReg=[object Object]`）。缓解（part05 刀k363 臂）：`_zwParseEl.prototype` 补 `customElementRegistry` 解析器 accessor（undefined→typed 读面；part03 构造点不嫁接刀114 bridge＝链上无 Element.prototype accessor 的读洞）。修复域＝R158 重建保真（身份/槽传递），涉及查询机制主干，本刀不动（BASE-Pass 机制未定位：BASE 同结构同路径下该查询如何达真节点待考古）。

### 1.5 发射门 plain 页伪影（r3 englib 判读追溯发现，r4 修复）

- **定谳链**：r3 englib 40F vs 家基底 39F＝恰 −1P/+1F，comm 唯一新红 `r380_fused_innerhtml_and_text_registry_children`（零 GONE；桥测镜像 WPT `dom/nodes/remove-next-sibling-during-replace-with.html`）→ 追溯发现真实 WPT 页同形翻红（solo Fail，断言 `container.innerHTML === '<span>New </span><span>content</span>'` 无边界属性）＝**真兼容回归**。r1–r3 电池无 dom 语料腿＝漏检口，r4 起补入全量 dom 腿。
- **三层不对称根因**（probe zz-k363f dump 实证 `pre.noBc=true | pre.own=null | post.noBc=true | post.own=null | post.ctx=[object Object] | post.id=same`）：① contents 克隆面 `_r145StampNoBc`（part04:2859）无条件深印全后代（NoBc 印＋`_ZW_CE_NULL_REG` 槽）；② 插入 restamp `_zwCeAdoptStampSubtree` 门口卫兵（part03:17125 `!__zwCeScopedActive && !_zwCePageHasParseStamp() → return`）在 plain 页（零 scoped 活性零 parse 印章）拦下重钉 → null own 粘滞；③ 发射门（part04:3205）无页级门照读伪影 null own vs ctx=global（父链 walk）→ 误发射 `customelementregistry=""`。BASE 通过仅因 BASE 无发射门。spec：contents owner document 无 BC，克隆插入 BC 文档＝concept-node-adopt 文档变更 → 应重钉父域 global（WPT 期望串无属性＝同证）。
- **修复（r4 终字节）**：发射门加 `_k363px._zwCeNoBc !== true` 抑制——伪影集恰为「NoBc 印＋own null＋ctx 非 null」三元组，仅 plain 页共存（scoped/parse 印章页 A2 重钉把 NoBc 产物收敛进父域，NoBc-null 对不共存）；真实显式 null option 元素（createElement option，无 NoBc 印）不受影响；读不到印（undefined）fail-open 至 r3 行为。
- **页级门方案证伪记录**：首修尝试发射门挂 `__zwCeScopedActive || parseStamp` 页级门（与 restamp 门口同形）——page2「A null registry child of a global registry parent serializes the attribute」翻红：该流（global 父＋createElement null option 子）零 scoped API 置不了旗 → 页级门误杀真实发射。页级旗不携带「null 来源」信息，来源判别（NoBc 域印）才是正确分域轴。
- ** solo 五面复验（r4 字节）**：dom 页 Pass；zz-k363f 复跑 `ih=<span>New </span><script>…` 无发射且 `post.own=null` 身份读保留（spec-true）；page1 26P/0F；page2 25P/0F（null-child 面恢复）；Element-innerHTML 11P/1F＝r3 态（仅 insertAdjacentHTML BASE 红面）；r380 桥测 solo ok。zz-k363f 探针页已 sweep 出 dom 语料（设计恒 F，记账不重跑；存档 evidence/k363-probes/）。

## 2. 电池判读

### 2.1 r1 电池（发现轮，字节含 trace 清理后三修复前）

- wc **22028P/258F/10T** vs BASE（k362r4 `wc.new.norm`）21990P/296F/10T＝+38P/−38F、T 10=10 恒等：NEWIN 40Pass（目标双页 33＋keep-null 5＋2）＋2Fail（§1.3）；GONE 40Fail＋2Pass 与 NEWIN 逐行对账、零静默丢失。
- domparsing **3062P/345F/7T** vs BASE（k362 `dp-B.norm`）3070P/337F/7T＝−8P/+8F：XMLSerializer-serializeToString 5×＋xml-empty-nodes 3×（§1.3 seed/tokenizer 两根因）；GONE Pass 8 行与 NEWIN Fail 8 行逐行对账。
- tt/englib 腿在链中被本席终止（判读由 r2 腿替代——§1.3 修复改 bin 字节，r1 全腿作废）。

### 2.2 r2 电池（字节：Fix A1＋B1＋B2；r2 solo 已验 B1/B2、证伪 A1）

- solo 快腿：page1 26P/0F（r7）、page2 25P/0F（r4）、dp-ser **29P/4F** vs BASE 27P/6F＝+2P/−2F（B2 serializer 翻转恢复）、dp-empty 4P/4F＝BASE 恒等（B1 注释恢复）。
- wc **22028P/258F/10T** 与 r1 逐字节恒等＝A1 未达（同 2 newF：Element-innerHTML template 面、scoped-registry-append adoption 面；40 胜面全保持、dupes 空）。
- domparsing **3071P/336F/7T** vs BASE 3070P/337F/7T＝**+1P/−1F**：comm 单行翻回（XMLSerializer「drops element prefix if namespace same as inherited default」Pass）——B1+B2 恢复 r1 全部 8F 后再收割同簇第 9 案（B2 rewire 使 setAttributeNS 写面全簇可见）。零新增 Fail。
- domxpath **1156P/10F/0T** vs BASE 1153P/13F＝**+3P/−3F**（fns-name-related 1/3/4 翻绿）＋16 行 Pass→Pass 消息差（断言消息内嵌序列化带 `data-zw-empty-ns=""`——刀116' 标记经 B2 rewire 进入消息序列化；状态零变化非回归）。
- tt **待补**（r2 腿 03:44 完跑）；englib **待补**。

### 2.3 r3 电池（终字节：A2 contents 域印＋旗 NoBc 判定＋_zwParseEl accessor）

- solo：page1 **26P/0F**（r8）、page2 **25P/0F**（r5）双页零回归；dp-ser 29P/4F（B2 面恒等）；Element-innerHTML solo 页 Fail 集只剩 BASE 红面（insertAdjacentHTML）＝template 面 177 **P 回归消除**（probe e4 `postReg=[object Object] innerReg=[object Object]`）。
- wc **22029P/257F/10T** vs BASE 21990P/296F/10T＝**+39P/−39F**、T 10=10：NEWIN 40Pass＋**恰 1 Fail**（§1.4 遗留面——r2 同位 2 newF 消一）；GONE 40Fail＋1Pass 逐行 1:1 对账、dupes 零。
- dp **3071P/336F/7T** vs BASE 3070P/337F/7T＝+1P/−1F，与 r2 恒等（B2 serializer prefix-drop 第 9 案保持，零新增）。
- domxpath **1156P/10F/0T** vs BASE 1153P/13F＝+3P/−3F 与 r2 恒等（fns-name-related 1/3/4 保持）；NEWIN Fail 空、16 行 Pass→Pass 消息差不变（状态零变化）。
- tt **2963P/19F/16T**＝BASE 逐位恒等（changed=0）——A2＋accessor 零 collateral 直证。
- englib **4640P/40F** vs 家基底 4641P/39F＝−1P/+1F：comm 唯一新红 `r380_fused_innerhtml_and_text_registry_children`（零 GONE）→ 追溯定谳 §1.5（发射门 plain 页伪影，真实 WPT 页同形翻红），r4 修复臂复验。

### 2.4 r4 电池（终字节：§1.5 NoBc 发射抑制；新增全量 dom 腿）

- solo：page1 **26P/0F**（r9）、page2 **25P/0F**（r6）、dp-ser **29P/4F**（r3 恒等）。
- wc **22029P/257F/10T**＝r3 恒等（vs BASE 21990P/296F/10T＝+39P/−39F；NEWIN Fail 恰 §1.4 遗留 1 行、GONE 39 行全为刀面胜面）——NoBc 抑制对 wc 零 collateral。
- dp **3071P/336F/7T**＝r2/r3 恒等（comm 单行 serializer prefix-drop 第 9 案）；domxpath **1156P/10F/0T**＝r2/r3 恒等（NEWIN Fail 空，16 行 Pass→Pass 消息差不变）；tt **2963P/19F/16T** 2998 行 norm 双向 comm 空＝逐位恒等。
- **dom 全量 60415P/130F/6T**（r4 新增腿）：F/T 与 k362 广域 smoke 锚 60477P/130F/6T 恰等、`remove-next-sibling-during-replace-with` **Pass**、Fail 直方图全落已知递延族（Range-shadow 17/event-not-fully-active 17/namespaced 14/selector-engine 8/xpath-detached 7 等）；−62P 在已知截断噪声带（Range-mutations ±150 谱）。行级锚缺（k362 smoke 无 norm 存档）＝F 计数＋族构成＋目标页三证记档；行级 dom 基线自 r4 norm 起建（dom4 留档 /tmp/k363-work）。
- englib **4641P/39F**，fails 清单 39/39 双向 comm 空＝**家基底逐名恒等**——r380 桥测恢复，§1.5 修复零漂移。
- r4 判读总账：NoBc 发射抑制七腿零 collateral；k363 刀面全增益保持；唯一遗留＝§1.4 架构级 1F。

