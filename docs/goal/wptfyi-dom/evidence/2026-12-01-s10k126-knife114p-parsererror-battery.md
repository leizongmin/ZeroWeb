# s10k126 · 刀114' XML mime well-formedness 校验＋parsererror 错误文档双臂电池判读

- 日期：2026-12-01
- 刀面：commit `70b34d4e4`（发射本地号 `fcd1838cf`，并席流 rebase 收编号变，on `58e091524`；blob 锚不受号变影响）＝`crates/engine/src/js_dom_shim/part02.js` +376（`_zwXmlWf114` 扫描器：XML 1.0 WF 根唯一/嵌套匹配/属性引号/QName/xmlns 保留前缀 xmlns:xmlns 判废/实体引用声明性/PUBLIC 必跟 SystemLiteral/根后残尾/`]]>` 禁令＋`_zwXmlNorm114` 归一化：内部子集剥除/CDATA 展开转义文本/ENTITY 展开/孤立代理→U+FFFD＋parseFromString 钩子＋doc.doctype face）＋常驻钉 `part201_k114_parsererror_pins.rs` +210 六面与刀同提交＋`js_dom_bridge_tests.rs` 注册
- 错误文档 hybrid 形：失败换 Firefox 形合成错误文档（documentElement＝mozilla ns `parsererror` 根）＋Blink 兼容（根前 PI/注释保留 prolog——PI-attributes xml-parser 源 firstChild 断言依赖）；合法路径归一化后走既有 HTML 管线，解析后端零改动
- 双席收敛（单刀双执行体）：并席（zeroweb-3-34）独立构建发射单臂 B 电池 `/tmp/k114-battery.sh`（`612e56a1`，21:22→21:46Z 九腿含 domxpath）；本席 A 臂互补 `/tmp/k114a-legs.sh`（`d2304e0b`，21:47→22:12Z 九腿同序）；**两席独立 release 构建 bin md5 恒等（`612e56a1`）＝确定性构建互证**；本席原双臂发射器取消避免 CPU 争抢毒化，A/B 腿日志前缀错开（k114-leg-*.log／k114A-leg-*.log）零文件碰撞
- 双臂：A=`d2304e0b0dbbde18ed4730eb1e7c56e4`（父基 58e091524 part02 face，含 113' XPath 字节）／B=`612e56a145ed3552241179d7fa3cd939`（刀体；python 原始字节计数特征串 A 全 0/B 命中 Wf114×2/Norm114×2/Esc114×5/_wf114×13——grep 对 132MB bin 静默失效勿用）
- 发射锚：双席同 WANT_HEAD `fcd1838cf`，shim md5 断言（并席）＋bin md5 冻结（双席）；发射窗 HEAD 零移动、树净

## 判读（F 多重集 comm `/tmp/k114-verdict.sh`；方向＝FIXED A-red-B-green / ADDED A-green-B-red）

| 腿 | A | B | FIXED | ADDED |
|----|---|---|-------|-------|
| solo(idlharness) | 2710P/7F/0T | 2710P/7F/0T | 0 | 0 |
| **domparsing** | **1378P/167F/1T** | **1403P/142F/1T** | **25** | **0** |
| dom | 60301P/8F/3T | 60265P/8F/3T | 0 | 0 |
| quirks | 40P/35F/0T | 40P/35F/0T | 0 | 0 |
| web-components | 17643P/898F/20T | 17864P/898F/20T | 0 | 0 |
| domxpath | 126P/0F/1T | 126P/0F/1T | 0 | 0 |
| tt | 2289P/15F/18T | 2289P/15F/18T | 0 | 0 |
| san | 773P/5F/0T | 773P/5F/0T | 0 | 0 |
| ref | rc=0 双臂 | rc=0 双臂 | — | — |

- domparsing FIXED 25 行逐页＝parsererror 19＋xml（error-doc）4＋internal-subset 1＋doctype 1；ADDED=0
- ΔP 三重闭合：ΔP +25（1378→1403）＝−ΔF 25（167→142）＝B-only Pass 25（Pass 多重集 comm：A-only=0 零丢失，B-only 25 全落四目标页）——零页预算截断分量，纯 F→P 翻转
- A 臂 domparsing 1378P/167F/1T 与 k112 B 臂（71c64aed，s10k125）逐数相同＝跨电池互证（A 臂虽含 113' 字节，domparsing 域无涉）
- solo 双臂字节恒等（351603 bytes，2710P/7F）＝刀面 solo 域零涉；solo 7F 对 k112 窗 11F＝113' 收 4F 的独立证据（enumerable 6 中 4 项翻绿，余挂账）
- quirks/tt/san/domxpath 逐数恒等；dom ΔP −36／wc ΔP +221 均 F 集恒等（8F/898F 双臂同）下的巨页截断落位，按 dom-leg 逐文件判读基线属已知噪声非回归（Range-mutations 同族）
- ref 双臂 rc=0

## solo 全腿核（发射前，本席）

`/tmp/k114-solo-dp.log` domparsing 1403P/142F/1T（对 B 臂基线 1378P/167F −25F 恰中靶心，目标红页零残留）；`/tmp/k114-solo-quirks.log` 40P/35F 恒等；`/tmp/k114-solo-dx.log` domxpath 126P/0F 恒等

## 常驻钉（与刀同提交）

`part201_k114_parsererror_pins.rs` 六面：①畸形谱 error-doc 形（6 形抽样＋contentType 保持＋合法 XML 守卫）②DOCTYPE SystemLiteral 三案（corpus 镜像）③PI-only 错误文档 firstChild PI 视图（nodeType 7）④CDATA 代理归一化（孤立→FFFD/合法对保留）⑤内部子集 doctype face＋ENTITY 展开＋doctype 序列化 ⑥HTML mime 零变化守卫。本地 7/7 绿（filter 'k114' 另含既有撞号测试 `test_k114_fn_prelude_cssom_pins` 同绿）

## 迭代考古

- 首轮钉跑 4/6：真因三个——②本席原稿 `missing.namespaceURI` 写漏 `.documentElement`（Document 无 namespaceURI，**并行席在飞修正采纳 KEEP**，归属按 NOTICE 协议记档）＋③nodeType 错写 8（PI face＝7 PROCESSING_INSTRUCTION_NODE，corpus 同款）＋⑥HTML mime documentElement 恒 html（错写 span）；⑤三元优先级 bug（`dt ? X : '' === Y ? a : b` 右结合错臂）发射前修
- 刀体 solo1 曾 19F→1F：xmlns:xmlns 保留前缀声明 attr 臂漏判（草稿有、成文脱落），补 `aParts[0]==='xmlns' && aParts[1]==='xmlns'` 判废后清零；XMLDecl 判定 `slice(i+2,i+6)==='xml'` 恒 false 改正则 target＋i===0 限定
- 双席撞号消歧：同刀双执行体独立发射器（并席单臂 B 先射，本席让位改 A 臂互补），NOTICE 协议落账合并收编

## 残面（挂账更新）

- ~~parsererror 错误文档合成（well-formedness 校验器级）：error-doc ×4＋parsererror 19F＋doctype 1F＋internal-subset 1F~~ → **本刀全清 25F**
- xml-parse-serialize-roundtrip CDATA ×2 双臂恒红（marker 逐字节比较需 CDATASection 节点保留，本刀 CDATA→text 展开不触碰其红集）
- stylesheets 6F（`doc.styleSheets` 薄产物未装配）
- xml-scripting-support-disabled 4F（importNode/appendChild 跨工厂节点面）
- XHR responseXML 文档共用 `_zwParsedDoc` 工厂：构造器标记 face 同源；location null 偏差注记（语料无 xhr/ 腿不覆盖）
- solo idlharness 残 7F（刀111' WebIDL 形欠账余量：enumerable 余量＋evaluate arity＋XPathExpression brand＋既有 1F，兄弟席 XPath 线域）

## 口径

- s10k120 权威基线后 domparsing F 198→142（−56＝刀110' +15＋刀112' +16＋刀114' +25）；wptfyi domparsing 簇残 142F 中 stream-* 家族 63＋XMLSerializer 24＋mxss 30 等非本簇
- 计数复核注记：并席收账（9e659e774，主账）记 domparsing 1378P/168F→1403P/143F；本席 LC_ALL=C awk 复测同批日志（k114A-leg/k114-leg-domparsing.log）＝1378P/167F／1403P/142F，与 s10k125 对同字节基（k112B 71c64aed）记账 1378P/167F 一致——±1 计数差留审计，R=25/A=0 双账一致
- 本席 A 臂九腿（k114A-leg-*.log，d2304e0b 同基含 113' 字节）＝主账「solo/dom −4F＝113' carryover」推断的直接复证：A/B 全腿 F 多重集零差（solo 2710P/7F、dom 8F 双臂恒等），113' carryover 归属闭合
- DC-3 校准线 ≥94,093（pin 31597693 口径）
