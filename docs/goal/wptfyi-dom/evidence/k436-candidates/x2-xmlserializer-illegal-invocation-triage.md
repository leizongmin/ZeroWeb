# X2 triage：XMLSerializer-serializeToString 4F「Illegal invocation」

2026-12-18 · 席 r1493367（k436 候选 B 预研，k435 作者席在飞期只读静态考古；零树改动零 solo）
上游：xhtml-xml-serialization-triage.md X2 段（21F 八簇之一，4F）。
判据源：k433b-landing-battery/battery-k433-r3-b-domparsing.log L1320-1335（96F 池权威）。

## 案情

`domparsing/XMLSerializer-serializeToString.html` 30 子测 26P/4F。四案失败形态统一：
裸 `Illegal invocation`（TypeError，无断言上下文＝测试体未捕获异常），非断言红。

| 失败子测 | 测试体关键调用 |
|---|---|
| attribute serialization takes into account of following xmlns:* | `(new Document()).createElement('root')` + `setAttributeNS(uri1,'p:foobar',…)` + `setAttributeNS(XMLNS,'xmlns:p',…)` + serialize |
| start tag serialization takes into account of its xmlns:* attributes | `(new Document()).createElementNS('uri1','p:root')` + `setAttributeNS(XMLNS,'xmlns:p','uri2')` + serialize |
| start tag serialization applied the original prefix … ancestor element | `(new Document()).createElement('root')` + `setAttributeNS(XMLNS,'xmlns:p','uri2')` + `ownerDocument.createElementNS` + serialize |
| no special handling for XLink namespace | `(new Document()).createElement('root')` + `setAttributeNS(xlink,'href','v')` + serialize |

**语料内差分定谳（无需探针已证）**：全页唯一共同因子＝`(new Document())` 构造的
脱离文档元素。25 个绿案全部走 DOMParser text/xml 文档（`parse()`）或主文档
proxy 世界；4 红案全部走 `new Document()`。四案调用面互异（含 F4 无 xmlns:*、
无前缀生成需求的 xlink href 案）仍同形抛错 ⇒ 抛点在四案共享的最小公调用链上，
与 xmlns/前缀逻辑无关。

## 机制图（静态取证）

调用链与抛点候选（按证据强度排序）：

1. **序列化器无条件读文档级 contentType**（part02 k116' serializeToString 尾，
   `var od = node.nodeType === 9 ? node : node.ownerDocument; var ct = od && od.contentType ? …`）——
   四案全部必经（serialize 是共享尾调用）。
2. **contentType getter 带品牌门**（part16-interface-proto.js:1481）：
   `if (!(this instanceof globalThis.Document)) throw new TypeError('Illegal invocation')`。
   同形门还有 Document.prototype 的 firstElementChild/lastElementChild（1487/1495+）。
   若 `new Document()` 产物的原型接线失效/被置换，四案在 serialize 尾同一行齐炸——
   与「调用面互异仍同形抛错」完全吻合。
3. **`new Document()` 构造器**（part03:4255）＝`_makeDetachedDocument('')`（40984）
   ＋`__zwContentType='application/xml'`＋`_docNS=null`。**接线行已定位**（后补考古）：
   part03:45008-45013 R128 `Object.setPrototypeOf(doc, globalThis.Document.prototype)`
   （工厂尾，条件 `globalThis.Document && .prototype`——页期恒真）。即 instanceof
   Document 静态应过 ⇒ S2（contentType getter 抛错）主嫌疑**降级**：除非构造后有
   后置置换（消费方 setPrototypeOf）或运行时 `globalThis.Document` 在工厂尾时点
   异常。主嫌疑重排到共享尾 S6（序列化器 element/document 分派内部成员触达）与
   元素级门（S4/S5/S7）。探针 S1-S8 不变（全谱判别）。
4. **k176 注册表缺口**：注册点分布（grep 全 shim）＝MEl 工厂尾 part03:38301（元素
   已登记）、DOMParser 文档 part02:9156、doctype part03:4321、MText/MComment/MCData
   39511/39514/39525——**detached 文档本体零注册**。k176 设计注释宣称「登记点＝…
   detached/parser/主文档字面量」三件，detached 腿实际缺失。contentType getter 走
   instanceof 不走注册表，故注册缺口不直接产生本案抛错，但属同域欠账（备修复项）。
5. 已排除的候选（各有一票否决证据）：
   - `setAttributeNS` 缺方法/门——MEl own 直挂（part03:37899 附近 R96），own 属性
     在 R290 `setPrototypeOf(e, Element.prototype)` 换链后幸存；
   - TT 门——`_zwTtAttrSinkData` 首行 `!enforced && !roActive → return null`，非
     TT 页短路；
   - 序列化器属性读取——`_zwSer116Attrs` 世界①短路读 own `_zwAttrsRaw()`
     （part03 defineProperty own），不触原型门；
   - serializer 接收方——prototype 直挂（part02:9505），无品牌检查。

## 探针计划（zz-k436-x2-probe.html，per-step 三值记录）

- S1 `new Document()` 构造；S2 直接读 `doc.contentType`（决定性步——S1 过 S2 炸
  ＝原型接线失效实证）；S3 `Object.getPrototypeOf(doc) === Document.prototype` 布尔
  ＋`doc instanceof Document`（禁布尔压塑，记三值）；S4 createElement；
  S5 setAttributeNS×2（F1 原序）；S6 serializeToString；S7 createElementNS（F2 面）。
- 旁证步：`Object.getPrototypeOf(doc).__proto__` 链名打印（接线被置换到哪一环）。

## 修复形状草案（按探针结果分叉）

- **S2 红（文档级，主嫌疑）**：补 `_makeDetachedDocument` 尾（或 4255 构造器尾）的
  Document.prototype 无条件接线；若接线已存在但被后置置换（R290 族），按置换点收窄。
  同步补 detached 文档 k176 注册（补齐设计契约缺失腿，防后续同域案）。
- **S4/S5 红（元素级）**：定位换链后解析到带门原型的具体成员，按 own 直落或工厂
  注册收窄。
- 预期收益：X2 4F 全收；**跨页 halo 已考古否证**——k433b r3-b dom 腿 129F 中
  Illegal invocation 零命中（签名独占本页），dom 语料无 `_makeDetachedDocument`
  文档级门的其它消费案；修复面收益按 4F 记。
- 同工厂消费面（`implementation.createDocument/createHTMLDocument` 族）跨页 halo
  需修复后全量 dom+dp 腿判读对账。
- 关联：X1（innerHTML XML 序列化臂，verifier 席已认领）与本案同属 XML 文档序列化
  族但机制不相交（X1＝序列化分支缺失，X2＝脱离文档对象身份门）；刀序无依赖，可
  独立小刀（预期单点接线＋注册，shim 1-2 处）。

## 勘形补笔（2026-12-18 · 电池窗内只读复核，k435 a/dom 腿在飞期）

1. **第 4 条「detached 文档本体零注册」作废**：part03:45039 存在
   `try { if (globalThis.__zwK176Reg) globalThis.__zwK176Reg(doc); }`，注释明言
   「frame 文档/new Document()/createHTMLDocument 产物全经本工厂」。此前 grep 用
   `head` 截断漏检（截断教训再犯，引以为戒）。
2. **「懒接线」假说证伪**：ensureTree 括号计数闭合于 41055（仅深树嫁接惰性件）；
   骨架 docEl 是外层急切 plain object（41986）；R128 doc 接线（45013）、constructor
   getter（45019）、k176 登记（45039）全在 `_makeDetachedDocument` 外层函数体
   **急切执行** ⇒ `new Document()` 产物出厂即接线＋注册＋印章（4255 构造器随后
   own 补 `__zwContentType/__zwCtorDocument/_docNS/location`，无剥离）。
3. **元素面静态排除收齐**：setAttributeNS 为 MEl own 直挂（37935，R96），body
   （33710）TT 门非 TT 页短路、无 Illegal-invocation 抛点；刀80 stub 脸经查为
   AbortSignal.any 专属（part02:1459），part16:1286/1296 NS 条目是 arity 表非 stub。
4. **静态结论**：文档级与元素级身份门全部应过 ⇒ 剩余抛点高度收敛于序列化器内部分派
   （S6）——绿红差分因子收窄为「元素工厂不同」（DOMParser 解析工厂 vs `_zwMEl`），
   某序列化器可达成员的门验章在解析工厂产物上满足、`_zwMEl` 产物上缺失。
5. **探针升级**：/tmp 暂存件补 S9（parser vs MEl own 键集对称差——缺章直接显影）＋
   S10（双产物原型链顶构造名）。判读预期改写：S1-S5/S8 全绿为基线预期，红步即抛点；
   S9 对称差清单即修复面缺章清单（若 S6 红而 S9 非空）。
6. **contentType 读面不对称对（补笔三，2026-12-18 12:5x）**：
   - `_zwDocCreateElementFor` part03:40765 **裸读** `doc.contentType`（R130 HTML-ness
     判，无 try 包裹）——若 getter 门在运行时抛，createElement 即裸抛 Illegal
     invocation，四案全灭于 S4，与语料形态吻合；createElementNS（32073 族）同面。
   - serializeToString mime 探测 part02:9509 **try 吞**（`_eK116mime`）——文档级
     contentType 门即使抛也被吞、xmlMime 静默降级 false，不可能成为语料裸抛源。
   - 该不对称对使抛点先验重排：S4（经 40765 contentType 裸读）≥ S6 > S5。
   - getter 门成立前提＝R128 接线失败（instanceof 假）——工厂域无 freeze/seal
     （grep 40984-45200 零命中），setPrototypeOf 静态应不抛；若探针 S2 红且 S3a
     false，即接线运行时失效实证，修复形状＝工厂尾接线健壮化（改 defineProperty
     __proto__ 或序前置）＋ 9509/40765 读面统一化评估。
   - 若 S2 绿（getter 过）则 40765 不可能抛，抛点回落 S5/S6，探针照常判别。
