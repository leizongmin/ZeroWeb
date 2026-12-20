# s10k123 · 刀110' DOMParser 产物 doc 规范形双臂电池判读

- 日期：2026-12-01
- 刀面：`crates/engine/src/js_dom_shim/part02.js` 102 行插入（发射本地号 `e1177817b`，兄弟席 push 链 rebase 收编为 **`286be6184`**，与 k109' `e30bfdbf6→aacde74bc` 号变同构；blob/byte 锚不受号变影响）
- 发射器：`/tmp/k110-ab-battery.sh`（HEAD 断言 `e1177817beb479b14e2f05f7e822ae753170f23f`＋双臂 md5 冻结字面量 exec 前断言）
- 双臂：A=父基 bin `c95b107154d949b678af27842fbecdc9`（五特征串 0）／B=刀体 bin `8e72a71e6624870a4c8ee68369c007e7`（`__zwThinDoc110`×3＋`_e110hi`×1＋`__zwDocHasInstance110`×2＋`_doM110`×3＋桥串 0 撤桥确认；python 原始字节计数，grep 对 132MB bin 静默失效勿用）
- 腿序：solo(idlharness)/domparsing/dom/quirks/web-components/tt/san/ref 串行 A→B，test-guard 900–1500s；A 臂 18:52→19:18Z、B 臂 19:18→19:43Z

## 六刀面

1. mimeType 枚举校验前置（TT sink 之前抛 TypeError，spec `DOMParserSupportedType`）
2. URL/documentURI/**baseURI** own 三设＝入口文档 URL（`_zwK91Set` defineProperty 形，绕原型 accessor）
3. compatMode DOCTYPE 探测（HTML mime；name=='html' ASCII 不敏感→CSS1Compat 否则 BackCompat；XML 不设）
4. documentElement 实体置换（**仅 text/html**：`_ensureMutTree()` 物化＋ownerDocument 接线；xhtml+xml 收窄——物化实体强带 HTML ns 破 XML `ns=null` 断言，solo4 实证后收窄）
5. location accessor 恒 null（inert 文档无浏览上下文）
6. instanceof Document 外科面：`Document[Symbol.hasInstance]` this 分流守卫＋`__zwThinDoc110` own 印放行薄产物；其余对象回落 `Function.prototype[Symbol.hasInstance].call`＝OrdinaryHasInstance 原语义（真实文档链走查零变化）

## 判读（F 多重集 comm，`/tmp/k110-verdict.sh`）

| 腿 | A | B | FIXED | ADDED |
|----|---|---|-------|-------|
| solo(idlharness) | 2716P/1F | 2716P/1F | 0 | 0 |
| **domparsing** | **1337P/198F/1T** | **1352P/183F/1T** | **15** | **0** |
| dom | 60357P/2F/3T | 60271P/2F/4T | 0 | 0 |
| quirks | 40P/35F | 40P/35F | 0 | 0 |
| web-components | 17445P/898F/21T | 17281P/898F/20T | 0 | 0 |
| tt | 2289P/15F/18T | 2289P/15F/18T | 0 | 0 |
| san | 773P/5F | 773P/5F | 0 | 0 |
| ref | rc=0 双臂 | rc=0 双臂 | — | — |

- domparsing ΔP +15＝−ΔF 恰等闭合；FIXED 15 行＝html 6（compatMode ×2＋Location＋tag soup＋noembed＋enum…）＋url-moretests 5（URL/documentURI 断言）＋xml 4（parse-correct ×4 checkMetadata 全链）
- dom −86P／wc −164P：F 集逐行恒等下的巨页截断落位＋Timeout 漂移（dom 3→4、wc 21→20），按 dom-leg 逐文件判读基线属已知噪声非回归（Range-mutations 双页 ±150+ 同族）
- solo idlharness 2716P/1F 双臂恒等＝hasInstance 静态扩展未触 interface-object 不变量
- quirks/tt/san 逐数恒等＝零漂移

## 迭代考古（solo 五演，教训在案）

| 演 | 状态 | F | 结论 |
|----|------|---|------|
| solo1 | URL/compatMode/实体置换/location 面，**模块期桥空转** | 55 | part02 eval 时点 globalThis.Document 未装配＝try 静默跳过桥永不接 |
| solo2 | 桥改构造期触发 | 64 | **九红**＝getter-only accessor（contentType set:undefined 形）遮断 own 赋值＋继承 getter 读薄槽 undefined；零翻绿撤桥 |
| solo3 | 撤桥＋baseURI own | 55 | 与 solo1 多重集恒等；baseURI 断言翻绿后测试推进到 `assert_true(doc instanceof Document)`（首断言真形） |
| solo4 | hasInstance 无 this 守卫 | 60 | parse-correct ×3 翻绿但 **XMLDocument assert_false 八案全破**——XMLDocument/HTMLDocument 子接口构造器经 `setPrototypeOf(Sub, Document)` 继承链解析到扩展 |
| solo5 | this 分流守卫＋③收窄 text/html | **51** | xml 页仅剩 error-doc ×4（parsererror 合成挂账）；零新增 |

关键语料事实：`DOMParser-parseFromString-xml.html` "XMLDocument interface" 子测是 `assert_false(doc instanceof XMLDocument)`（薄产物链天然 false 即绿）——此前「Should be Document instanceof 全红」归因误向，真红簇是 checkMetadata 的 URL/documentURI/baseURI 元数据断言。

## 残面（挂账）

- parsererror 错误文档合成未实现（well-formedness 校验器级）：error-doc ×4＋parsererror 页 19F（17 元素缺失去＋2 CDATA 包装形）＋doctype 1F＋internal-subset 1F
- iframe child.DOMParser 装配面（part05 window 构造器域）：url-moretests 残 16F（child.DOMParser is not a constructor ×5＋prototype undefined ×5＋其余 6）
- stylesheets 6F（`doc.styleSheets` 薄产物未装配）
- xml-scripting-support-disabled 4F（importNode/appendChild 跨工厂节点类型面）
- XHR responseXML 文档共用 `_zwParsedDoc` 工厂：location accessor 对 XHR 文档返 null 与 spec 响应 URL 语义有偏差，语料腿（无 xhr/ 目录）不覆盖，挂 spec 偏差注记

## 口径

- s10k120 八腿实测快照 82,257P 为权威基线；本轮 domparsing 腿 +15（198F→183F）。兄弟席刀111（s10k122）domxpath 腿 +38 与本刀 disjoint，s10k120 后累计 **+53**
- DC-3 校准线 ≥94,093（pin 31597693 口径）
