# 刀114' 判读：DOMParser XML mime well-formedness 前置校验＋parsererror 错误文档合成（s10k126）

**刀体 commit** `fcd1838cf`（part02.js +376：`_zwXmlWf114` 扫描器＋`_zwXmlNorm114` 归一化＋parseFromString 集成＋doc.doctype face；part201_k114_parsererror_pins.rs 常驻钉六测＋js_dom_bridge_tests.rs 注册）。上游钉面语料：`DOMParser-parseFromString-xml-parsererror.html`（17 畸形谱＋4 mimeType＋2 CDATA 代理）、`xml.html`（error-doc ×4）、`xml-doctype.html`、`xml-internal-subset.html`。

## 背景（429 中断轮收养）

上一轮（s10k125 后）在 API 429 限流下中断：刀面＋钉已写完、`/tmp/k114-concat.js` 拼接语法检查通过、后台 solo 存活到会话死后（`/tmp/k114-solo-parsererror.log` 22P/1F，唯一红＝fragment 13 `xmlns:xmlns=""`）。中断前最后动作 05:13:19 已补 fragment 13 修复（保留前缀 xmlns 不可声明检查）——本轮收养时钉文件尚未按实跑订正。

## 钉测试三轮收敛

首轮 4/7：三失败全为**钉期望编码错**非刀面缺陷（逐条对 DOM 规范与 shim 实况定谳）：
1. `html_mime_wf_bypass`：text/html 片段输入 documentElement.localName 断 `'span'`——真 Chrome 与 shim 均合成 `<html>` 根（HTML 解析语义），改断 `'html'`＋`getElementsByTagName('parsererror').length===0`；
2. `doctype_system_id`：断 `missing.namespaceURI`——Document 节点无 namespaceURI（undefined），改 `missing.documentElement.namespaceURI`；
3. `pi_only_error_firstchild`：断 `pi.nodeType === 8`——ProcessingInstruction nodeType = 7（8 是 Comment），改 7。
订正后终轮 **7/7 PASS**（`cargo test -p zero-engine --lib -- k114`，test-guard compile-first 包裹）。

## 电池判读（单臂 A/B，launch 21:22:06Z done 21:46:39Z）

bin `612e56a145ed3552241179d7fa3cd939`（HEAD `fcd1838cf` 冻结树，发射器内嵌 HEAD＋shim md5 `3b4510045318f5e26d70aa53a89d24a5` 双断言）；基线锚＝k112B 腿（pre-刀112' 后刀110' 态，HEAD 95240096f 域）。

| 腿 | 基线 F/T | 本轮 F/T | REMOVED | ADDED | 判定 |
|---|---|---|---|---|---|
| domparsing | 168（167F＋1T） | 143（142F＋1T） | **25** | **0** | 恰目标簇全清 |
| solo(idlharness) | 11 | 7 | 4 | 0 | 刀113' XPath carryover 非本刀 |
| dom | 15 | 11 | 4 | 0 | 同上＋Range 截断带 |
| quirks | 35 | 35 | 0 | 0 | 恒等 |
| web-components | 918 | 918 | 0 | 0 | 恒等 |
| domxpath | — | 126P/**0F**/1T | — | — | 刀113' 残簇收口首次验证（16F→0F，+16P） |
| trusted-types | 33 | 33 | 0 | 0 | 恒等 |
| sanitizer-api | 5 | 5 | 0 | 0 | 恒等 |
| reftest | 725/725 | 725/725（521＋204） | — | — | EXIT=0 全绿 |

**domparsing REMOVED=25 全清单**＝17 parsererror 畸形谱（未声明前缀/坏起止标签/交错闭合/缺值/未引号/保留前缀 xmlns:xmlns/坏 QName 数字前缀等）＋CDATA 代理 2（lone→U+FFFD/pair 保留）＋error-doc ×4（四 mime 断 mozilla ns parsererror 根 ns/localName/tagName）＋doctype ommitted SystemLiteral 1＋internal-subset 1（doctype face＋ENTITY `&x;` 展开＋XMLSerializer `<foo>y</foo>`/`<!DOCTYPE foo>`）。**P 算术**：1378P→1403P＝ΔP+25＝−ΔF 25 精确闭合。multiset 对账经 LC_ALL=C awk 提取（grep 对个别腿日志静默零输出再犯，wc 腿首查即中）。

**solo/dom REMOVED 键核验**（非本刀域）：`Document.evaluate` ×2＋`XPathExpression.evaluate`＋`createExpression` arity 族＝刀113'（`c38851a10`）三方法 WebIDL 形欠账收口，与 domxpath 腿 16F→0F 同源同时入账（刀113' 判读挂账「domxpath 电池 B 臂对 v5 基线」兑现）。

## census（以 s10k120 权威八腿 82,257P 为基）

刀110' +15＋刀112' +16＋刀114' +25（domparsing）＋刀113' +24（domxpath 16＋solo 4＋dom 4，本轮电池首次闭合）→ **82,337P，距 DC-3 校准线 ≥94,093 余 11,756**。dom 腿 +154P 中 +150 属 Range-mutations 截断带（F 集恒等），不入 census。

## 残面（domparsing 142F 构成）

stream 族 ~44（tentative/trusted-stream）＋mxss 30＋XMLSerializer 24＋stylesheets 6＋xml-scripting-support-disabled 4＋parsererror 页 0（全清）＋其余散单。下一候选：XMLSerializer 24F 簇（ns 前缀生成/声明面）或 web-components 898F 簇（s10k121 归因 B=AriaMixin CEReactions 单面刀）。

## 协作记

兄弟席（同 clone）在钉订正窗并行应用了 pin ③⑥ 同解修复（05:18:16，与本席独立结论恒等同形＝收敛同解，本席转核验方完成电池与收账）；html-semantics 流 docs 提交 `58e091524` 并入本地 main（域不相交）。
