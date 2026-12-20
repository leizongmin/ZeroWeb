# k436 候选只读 triage——domparsing 残池非 stream 面（xhtml/XML 序列化＋misc，21F）

日期：2026-12-18 12:2x · 本席：rally 轮 pid 1493367（新会话，接续 429 阵亡轮 93c4b688）· 刀号 k436 撞号三查已清（/tmp、master.md、commit 全无 k436 使用）。
数据源：`k433b-landing-battery/battery-fset-k433-r3-b-domparsing.txt`（**96F＝k433b 落库后权威残池**，B'' v11 同基臂＝现行 HEAD 79f5c1d4e 域）＋ r3-b 腿 log fail 详情 ＋ 语料页判据体逐案提炼。**纯只读 triage：本席未跑任何 solo/电池/构建**（同 clone 在飞 k435 作者席 1363405 正跑 defer-async/reentrancy solo＋bench-gate，本席避让重型入口）。

## 残池簇谱（96F）

| 簇 | F | 页数 | 归属 |
|----|---|------|------|
| stream 族（defer-async 11＋reentrancy 13＋fragment-context 9＋positional 8＋run-scripts-option 8＋TT×2 12＋live-document 6＋insertion-logic 4＋disconnected 2＋abort-unblocks×2 2） | 75 | 12 | **k435 作者席（3cbd39b6）在飞刀域**——其 scoping 见 `k435-candidates/stream-defer-async-triage.md` |
| X1 XHTML 序列化面 | 7 | 2 | 本 triage（innerhtml-03 5＋innerhtml-01 2） |
| X2 XMLSerializer 前缀/xmlns:* | 4 | 1 | 本 triage |
| X3 DOMParser XML 未声明实体错误文档 | 4 | 1 | 本 triage |
| X4 SVG-ns template | 2 | 1 | 本 triage |
| X5 XHTML ccf 外名域 html/head/body | 1 | 1 | 本 triage |
| X6 XHTML insertAdjacentHTML 不抛 | 1 | 1 | 本 triage |
| X7 ccf 未闭合 script 插入即执行 | 1 | 1 | 本 triage（与 k433b 解章臂同域，交互面须先探针） |
| X8 setHTML on html element 残点 | 1 | 1 | 本 triage（k406 已知残点） |
| X9 positional-methods 其余 | — | — | positional-methods 唯一 F 即 X8；无其余 |

## X1 XHTML 文档 innerHTML getter 走 HTML 序列化（7F，两页单机制）

- fail 证据（innerhtml-03.xhtml 5F）：期望 `<xmp xmlns="http://www.w3.org/1999/xhtml">…</xmp>` got 无 xmlns 声明；期望 `<br xmlns=… />` got `<br>`；期望 `<html:br xmlns:html=… />` got `<html:br></html:br>`；期望 `à×•… ` got `à×•…&nbsp;`（XML 序列化禁 HTML 命名实体——&nbsp; 非 XML 预定义五实体）。
- innerhtml-01.xhtml 2F：**GET** innerHTML 须对无效态抛 InvalidStateError——localName 含 `:` 的元素、含非 XML Char production 字符（`\f`）的 Text；本引擎 GET 不做 serialize-with-errors 前检。
- spec 锚：https://w3c.github.io/DOM-Parsing/#the-xml-fragment-serialization-algorithm（含 well-formed 前检步与 `xml-serializing an element` 的 xmlns 声明补齐/空元素 `/>`/前缀保留分支）。
- 机制：shim `_zwInnerHTMLGet`（part03.js:35936）恒走 `_zwMSerialize` HTML 序列化，无 mime 分叉。Rust 侧 `crates/dom/src/serializer.rs` 亦仅 HTML 模式（`serialize_node`，1006 行，无 xml 变体）。
- 修复形状草案：getter/setter 前按 ownerDocument contentType ∈ {application/xhtml+xml, text/xml, application/xml, image/svg+xml}（`__zwContentType` 槽语义，part03:4255 `new Document()` 同源）分叉 XML 序列化臂：①serialize-with-errors 前检（元素/属性 qname WF、Text/注释 Char production，违者 InvalidStateError）②fragment 根补 `xmlns`（HTML ns 默认域）/前缀保留③空元素 `/>`④转义仅 XML 五实体＋数值引用（nbsp 出字符）。外链面：`outerHTML` getter 同管道须同臂（镜 innerhtml-four-arm-surface-reach 先例——改前先 grep 消费面全集，警惕 k405 `__zw_attr_names` 活域教训）。
- 探针计划：先 solo 页证 getter 分叉点（trap 世界 vs MEl 世界两序列化路径各自消费面——innerhtml-01.xhtml 的 documentElement 是解析产物非 MEl）。

## X2 XMLSerializer 4F 恒 "Illegal invocation"（绑定层 TypeError，非断言红）

- fail 证据：四案 fail message 均仅 `Illegal invocation`（测试函数同步抛，未达断言）。四案共同操作：
  1. `(new Document()).createElement('root')` ＋ `setAttributeNS(XMLNS_NS,'xmlns:p',…)` ＋ serialize（'following xmlns:*' 案——注意 `new Document()` 本身已实装，part03:4255）。
  2. `(new Document()).createElementNS('uri1','p:root')` ＋ `setAttributeNS(XMLNS_NS,'xmlns:p','uri2')`（'its xmlns:*' 案）。
  3. `(new Document()).createElement('root')` ＋ `setAttributeNS(XMLNS_NS,'xmlns:p',…)` ＋ 子 `createElementNS('uri1','p:child')`（'original prefix' 案）。
  4. 'XLink' 案 body 待核（页面 inline script，'no special handling for XLink namespace unlike HTML serializer'）。
- 关键对照（同页绿案）：`setAttributeNS(XMLNS_URI,'xmlns',v)`（无前缀 xmlns）在 'inconsistent xmlns' 案**绿**；`setAttributeNS('uri2','xx:name',v)` 亦绿。四案独有面＝**带前缀的 `xmlns:p` 形名经 setAttributeNS** 或其序列化消费。
- 候选抛点（未定谳，须探针二分）：①setAttributeNS 对 `xmlns:p` 的 qname 校验/命名空间前缀冲突分支误抛 TypeError（'Illegal invocation' 全库抛点在 part08.js:61/121/1497/1527/1557/1566、part01b.js:83/104——绑定 brand check 族）②XMLSerializer 序列化读 `xmlns:p` 属性元数据（`_zwSer116Attrs` 三世界归一，part02.js:9235 起）时对 Attr 视图走错接收者。**先 probe：page 内逐语句 try/catch 打点**（probe 页须嵌测试名记 Pass 消息——wpt-probe-pass-messages-dropped 教训）。
- spec 锚：https://w3c.github.io/DOM-Parsing/#xml-serializing-an-element 步 5.3（属性循环 XMLNS 组处理）＋ DOM Standard validate/qualified name（setAttributeNS 对 XMLNS ns 的 prefix 合法域）。
- 修复形状草案：先二分定谳抛点再动刀——若在校验臂，放宽 XMLNS ns + `xmlns:*` qname 的合法组合（DOM Standard：validate qualified name 对 prefix `xmlns` 须 ns===XMLNS_NS）；若在序列化读面，补 Attr 归一第三世界的 `xmlns:p` 分支。

## X3 DOMParser XML 未声明命名实体不判废（4F 单机制）

- fail 证据（四 mime 同形）：`parseFromString('<foo>&times;<bar>&#215;</bar></foo>', type)` 期望错误文档（documentElement.namespaceURI === `http://www.mozilla.org/newlayout/xml/parsererror.xml`、localName parsererror）got namespaceURI **null**——即 `&times;` 未触发 WF error，解析成普通文档（root=foo，ns 恒 null）。
- 机制：k114 预检臂（`__zw_ent_ref_known` callback，callbacks.rs:1656）按 **HTML5 命名实体全表**放行——`&times;` 在表内 → 不判废。而 XML WF 域（含 application/xhtml+xml）未声明命名引用＝error（XML 仅预定义 amp/lt/gt/apos/quot＋数值；或 DTD 内部子集声明）。k114 注释自证其放行依据＝「wpt entity-1..15 页 2,231 实体逐个 parseFromString 断言无 parsererror」——该页组**不在本地语料**（find 全库无 entity-1..15），放行域与本案期望的张力须在刀内用上游页组仲裁：若彼页组实为内部子集声明形态，则本修复＝**放行域收窄至「XML 预定义五实体 ∪ 内部子集显式声明」**，HTML5 全表放行仅保留 text/html mime（XML mime 全收窄）；若彼页组确为裸引用＋XHTML mime＋断言无 parsererror，则上游两页自相矛盾，按非 tentative 本页（DOMParser-xml-character-entities.html 无 tentative 标）为准并记档上游差异。
- 交互面：k114 常驻钉 `part201_k114_parsererror_pins.rs` 的 missing/empty/quoted 案走表外路径不受影响；entity 展开臂（内部子集 face）保持。改后须复跑 parsererror 钉＋xml/ 语料腿防回退。
- spec 锚：https://w3c.github.io/DOM-Parsing/#dom-domparser-parsefromstring → XML Parsing（well-formedness: undeclared entity reference）＋ 错误文档合成（mozilla parsererror ns 印，k114 已建）。

## X4 SVG 命名域 template 被按 HTML template 特判（2F 单机制）

- fail 证据：`parseFromString('<!DOCTYPE html><svg><template>text</template></svg>','text/html')` 期望 template.namespaceURI SVG 域＋无 `content` 槽 got xhtml 域；innerHTML 路径同。
- 机制：HTML 树构建 foreign content 臂——`template` 不在 breakout 名单（b/blockquote/…/font 表），`<svg><template>` 应插入 **SVG 域普通元素**（无 template content model、无 content IDL）；本引擎 tokenizer/tree-builder 按本地名 `template` 无域判别特判。
- spec 锚：https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inforeign（any other start tag → adjust foreign attributes and insert foreign element）＋ https://html.spec.whatwg.org/multipage/scripting.html#the-template-element（HTML 域限定）。
- 修复形状：树构建 `template` 特判臂加「in foreign content 且非 HTML integration point」豁免（`_zwTplKidsOf`/`content` 槽/`textContent` 面０随之按普通元素语义）。消费面 grep：`_zwTplKidsOf`、template content model 印章点、R5000/R5001 template 域既有钉。
- 注意：此修复在 **zero-dom HTML 树构建**（Rust）或 shim 解析臂（须先定位 template 特判落点——grep tokenizer `template` 分支定谳），非序列化域。

## X5 XHTML createContextualFragment 按本地名剥 html/head/body（1F 单机制）

- fail 证据：`<html xmlns='非HTML域'>…` 片须**不剥**（期望首子 localName `html`）got `title`——本引擎按 localName 无域判别剥落外域 html 并连坐剥其 head/title。
- 同页绿案（HTML 域 html/head/body 剥落保子）证机制：剥落臂存在且对 HTML 域正确，缺**域判别**。
- spec 锚：https://w3c.github.io/DOM-Parsing/#dom-range-createcontextualfragment（XML documents：pop html/head/body —— HTML 命名域限定；非 HTML 域同名元素不特殊）。
- 代码锚：shim part06.js:16831 `createContextualFragment`（context 解析仅读 localName，part06.js:16915 附近 `ln !== 'html'`）＋其下游 XML 片解析剥落臂（定位：`__zw_parse_fragment_children` foreign 分支 callbacks.rs 侧或 dpu 面——刀内探针定位）。修复＝剥落判据加 `namespaceURI === HTML_NS` 前置。
- 注：本页其余 4 案（HTML 域剥落/保子/嵌套 html 剥 head-body）已绿＝剥落主体语义已对，单点小刀。
- **X5 预研补笔（2026-12-18 12:5x，k435 电池窗内只读）**：shim 侧机制实锤——part06:16915-16921
  上下文判定读 `ln` 后 `ns` **已读未用**（16920 捕获、下游零消费），判据
  `if (ln && ln !== 'html') ctxTag = ln` 对非 HTML 域 `html` 上下文误落 body context
  （ctxTag 喂 part06:17022 `__zw_parse_fragment_children(markup, ctxTag, scr)`）→
  body context 剥外域 html/head 连坐。shim 侧修复形状＝判据加域前置：
  `ln !== 'html' || ns !== 'http://www.w3.org/1999/xhtml'` 亦立 ctxTag。剥落臂本体在
  Rust 侧（callbacks.rs `__zw_parse_fragment_children`），刀内须核其 html/head/body
  剥落判据是否同样缺域前置（两平行臂齐改——style-attr 双臂先例）；X7（ccf script
  解章漏章）同函数域，与 X5 可并刀但 X7 有 k433b/k435 交互面须先对表。

## X6 XHTML 文档 insertAdjacentHTML 不抛（1F 单机制）

- fail 证据：XHTML 页 `content.insertAdjacentHTML("beforeend","<p>")` 期望 throw（XML 片解析 `<p>` 未闭合＝WF error → SYNTAX_ERR 域——判据体 `assert_throws_dom("SYNTAX_ERR",…)` 见页尾测试组）got 不抛（按 HTML 片解析成功）。
- 机制：insertAdjacentHTML 无 XML 文档分叉——shim 全走 HTML 片解析管道（part06/part14 面）。
- spec 锚：https://w3c.github.io/DOM-Parsing/#dom-element-insertadjacenthtml（fragment parsing algorithm step：XML 文档走 XML fragment 解析，WF error → SyntaxError）。
- 修复形状：与 X1/X5 共用「XML 文档片段管道」判定门（ownerDocument contentType 判 XML mime → XML 片解析臂）；X1/X5/X6 三案可同刀（一个门＋三个消费臂），注意 X1 是序列化读面、X5/X6 是解析写面，门同但臂异。
- **X6 预研补笔（2026-12-18 12:5x，电池窗内只读）**：锚点实锤——part03:16123
  plain 世界 `Element.prototype.insertAdjacentHTML`（_zwDefProtoMethod），解析面
  16186 无条件 `_zwMBuildBodyTree(String(text))`（无 contentType 分叉、无 WF error
  抛错路径、catch 吞 `_e22parse` 恒降级空树）→ 未闭合 `<p>` 依 HTML 语义解析成功
  不抛，与残 F 形态吻合。X5+X6 同刀时 mime 判定 helper 建议抽共享（`_zwDocIsXmlMime`
  型，`__zwContentType` ∈ {application/xhtml+xml, text/xml, application/xml,
  image/svg+xml}）——X1（verifier 席）序列化面同域，先落库者出 helper 后者消费，
  避免三臂各写一份判定。

## X7 createContextualFragment 未闭合 script 插入即执行（1F，k433b 交互面）

- fail 证据：`assert_false: createContextualFragment: must not run on insertion expected false got true`——ccf 产物未闭合 `<script>` 在插入时执行了。同页绿案：setHTMLUnsafe({runScripts:true}) / innerHTML 两法均绿（「already started」章已盖对），唯 ccf 路径漏章。
- **k433b 交互警示**：k433b（79f5c1d4e）刚动 `_p15ReleaseFragScripts` 解章臂（step 5.5 解析时点解章＋TT 信任章）——本残 F 在 r3 双臂（pre/post 刀）均红（NEW-F=0 已证非 k433b 回归），但修复面与 k433b 解章臂同域。**动刀前必先与 k435 作者席对表**（其 defer-async 刀重构 step 5.5/6/7 调度臂），并 solo 复验 k433b 五 shim 判据页不回退（external-scripts-async 族 23F 收编面）。
- spec 锚：https://w3c.github.io/DOM-Parsing/#dom-range-createcontextualfragment（产物 script 不自动执行；「already started」章语义）。

## X8 positional-methods setHTML on html element（1F，k406 已知残点）

- fail 证据：`Cannot read properties of null (reading 'textContent')`——setHTML on html element 成功路径后测试读某节点 textContent 得 null。k406 triage 已挂账（`k406-candidates/domparsing-stream-triage.md` misc 残点）。
- 关联面：k406 docEl/head/body 结构物化（R220/R221 靶点）落库后残余——setHTML（safe 面）对 html 元素的物化路径某槽未保鲜（对照 k406 facade rebind 保鲜臂的 safe 版）。刀内先 solo 页 bisection 定位读空点（querySelector 后 textContent 的目标节点缺失＝物化槽缺）。

## 候选排序（k435 之后下一刀，按单机制簇规模×内聚×风险）

1. **候选 A＝X1 XHTML/XML 序列化臂（7F）＋X3（4F）**：X1 单机制（getter mime 分叉＋XML 序列化臂）、收编效率最高；X3 独立小面可与 X1 同刀不同 arm。风险：序列化消费面广（outerHTML/serialization 对比臂），须全域 grep＋电池双臂。
2. **候选 B＝X2 XMLSerializer 非法调用四案（4F）**：先探针二分抛点再定刀形；若为 qname 校验臂单点则小刀。
3. **候选 C＝X4 SVG template（2F）＋X5（1F）＋X6（1F）**：三案独立小面，各单点；X5/X6 可与 X1 门共享。
4. X7（1F）须与 k435 作者席对表后单刀；X8（1F）k406 挂账随批。

## 协作与边界记档

- 本 triage 与 k435 作者席（stream defer-async/reentrancy 刀）**零写面重叠**：本席纯只读（无 solo/无构建/无树改动除本文档），k435 域 = stream 脚本调度臂（part15 `_posStream` 分类臂 2047-2147＋close 终局 2936-2955）。
- **stream-fragment-context.html（9F）按 API 名属 stream 族**，但其缺口（XML 文档 context 流式面 6F＝"uses the HTML parser"、Text 合并 2F、quirks 传播 1F）与 k435 scoping 的调度臂不同面——其「XML context」子面与本 triage X5/X6 的 XML 文档门同源，**建议 k435 落库后并入候选 A 的 XML 门臂统筹**，勿两席同时动。
- 双席 NOTICE：本席锚文件 /tmp/k436-triage-NOTICE.txt（笔迹锚，含本席 pid/会话与边界声明）；k435 作者席协作纪律按 [双席刀号撞号协议] 与 [限流复活席交叉火力] 先例。
- 本文档落库随 docs-only 提交；k435 作者席 landing 时 master.md 由其收账，本席不代写其刀面状态。
