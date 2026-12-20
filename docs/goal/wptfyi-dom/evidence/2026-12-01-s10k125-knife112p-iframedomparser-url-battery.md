# s10k125 · 刀112' per-realm DOMParser 包装＋实例创建窗 URL 双臂电池判读

- 日期：2026-12-01
- 刀面：commit `95240096f`（on `472aca55a` 刀111'）＝`crates/engine/src/js_dom_shim/part02.js` +19（`globalThis.DOMParser` 构造器标记 `this.__zwOwnerDocUrl112`＝实例创建窗 document.URL＋URL/documentURI/baseURI face 改实例 tag 优先）＋`part05.js` +25（`_zwMakeIframeWin` 转发对象清单补 per-realm `DOMParser` 包装：`IframeDOMParser` 内建主构造器实例＋覆写 own tag＋prototype 链接主构造器＋prototype 属性冻结——R295 Text/Comment 包装同构）
- 发射器：`/tmp/k112-ab-battery.sh`（chmod 400；HEAD 断言 `472aca55a2bb6ea489b6aeaf6940d9688969cfc5`＋双臂 md5 冻结字面量 exec 前断言）
- 双臂：A=`6e210093d9dbda4b422fb6a6e1bbf4b9`（父基 472aca55a＋刀112' face 外科摘除态：bin 特征串 owner112=0/IframeDP=0/XPathEB=3/thin110=3）／B=`71c64aedba4ee3f13c0393220c229609`（刀体：owner112×4/IframeDP×4/XPathEB×3/thin110×3；python 原始字节计数——grep 对 132MB bin 静默失效勿用）
- part06 冻结 `63e324328ab537ba85d6d262d15f7a9d` 三点断言（构建前后＋两臂间）＝A 臂构建期兄弟席在飞改写的漂移中性收口
- 腿序：solo(idlharness)/domparsing/dom/quirks/web-components/tt/san/ref 串行 A→B，test-guard 900–1500s（ref 无 mem guard 1200s）；A 臂 20:01→20:26Z、B 臂 20:26→20:52Z

## 判读（F 多重集 comm `verdict`＋Pass 多重集 comm 收口 ΔP 归因）

| 腿 | A | B | FIXED | ADDED |
|----|---|---|-------|-------|
| solo(idlharness) | 2706P/11F | 2706P/11F | 0 | 0 |
| **domparsing** | **1352P/183F/1T** | **1378P/167F/1T** | **16** | **0** |
| dom | 60184P/12F/3T | 60111P/12F/3T | 0 | 0 |
| quirks | 40P/35F | 40P/35F | 0 | 0 |
| web-components | 17959P/898F/20T | 17286P/898F/20T | 0 | 0 |
| tt | 2289P/15F/18T | 2289P/15F/18T | 0 | 0 |
| san | 773P/5F | 773P/5F | 0 | 0 |
| ref | rc=0 双臂 | rc=0 双臂 | — | — |

- domparsing FIXED 16 行＝url-moretests 单页全翻绿（判据体三类红全消：child.DOMParser is not a constructor ×5＋prototype undefined ×5＋其余 6）；ADDED=0
- domparsing ΔP +26 分离记账＝16（F→P 翻转）＋10（页预算显行揭示）：A 臂本页仅显 5P/16F（21/31 行，预算截断）／B 臂全显 31P/0F；B-only Pass 26 行全落目标页、A-only Pass 0 行＝零丢失，截断落位与语义增益不混计
- solo 11F 双臂恒等＝刀111'（472aca55a）Document.prototype fallback 三方法 WebIDL 形欠账（enumerable 6＋evaluate arity 2＋XPathExpression brand 2＋既有 1F）——本电池 bin 早于兄弟席刀113'（`c38851a10`）收口提交；A==B 逐数恒等证明本刀面 solo 域零涉
- dom ΔP −73／wc ΔP −673：F 集逐行恒等下的巨页截断落位＋T 恒等，按 dom-leg 逐文件判读基线属已知噪声非回归（Range-mutations ±150 同族）
- ref 双臂 rc=0，日志逐字节 diff 仅 Duration 0.37s/0.40s

## 发射考古（三败一成）

1. 一败＝sed 派生陷阱：k110 发射器内 md5 已是冻结真值非 `__MD5_A__` 占位符，`sed 's/__MD5_A__/../'` 匹配空气；`grep "__MD5_"=0` 形成假验证（真值残留 k110 旧 md5＋P 前缀未换）→ BIN_MD5 MISMATCH ABORT 静默写去 `/tmp/k110A-run.log`。冻结字面量必须对派生后脚本全文核对目标值，存在性 grep 不作数
2. 二败＝HEAD 被兄弟席刀111'（`472aca55a`）直接落库推进（叠于我 `95240096f` 之上，无 rebase 往来）→ WANT_HEAD 重锚后过
3. 三射 20:01:23Z 入跑成功
4. 误卷摘除：`git add part02.js` 曾卷入兄弟席在飞 XPathEvaluatorBase hunk（25 行）——guard 报告暴露后 `git apply --cached --reverse` 纯索引摘除（磁盘零写入；备份 `.acceptance/dps/k112-part02-staged-sweep-backup.patch`）
5. A 臂外科摘除＝`git apply --reverse /tmp/k112-my-face.patch` 摘自己已提交 hunks（`git checkout` 整文件会抹兄弟席未提交字节，弃用）；正贴恢复时 part05 上下文失配（原子性全不应用）＋part06 md5 -c FAILED（兄弟席在飞改写）→ 两臂重构建＋part06 md5 三点冻结收口

## solo 迭代（发射前已验）

`/tmp/k112-urlmore-solo1.log`：FILTER=url-moretests 31P/0F 整页翻绿（基线 16F 全清）；含 crossing/after navigation 异步双 onload 断言＝实例 tag 跨真导航（`iframe.src="/common/blank.html?2"`）存活

## 残面（挂账更新）

- ~~iframe child.DOMParser 装配面 url-moretests 16F~~ → **本刀全清**
- parsererror 错误文档合成未实现（well-formedness 校验器级）：error-doc ×4＋parsererror 页 19F＋doctype 1F＋internal-subset 1F
- stylesheets 6F（`doc.styleSheets` 薄产物未装配）
- xml-scripting-support-disabled 4F（importNode/appendChild 跨工厂节点面）
- XHR responseXML 文档共用 `_zwParsedDoc` 工厂：构造器标记 face 同源（`__zwOwnerDocUrl112` 取创建时 document.URL，XHR 响应 URL 语义偏差同挂账）；location null 偏差注记（语料无 xhr/ 腿不覆盖）

## 口径

- s10k120 权威基线后 domparsing F 198→167（−31＝刀110' +15＋刀112' +16）；兄弟席 XPath 线（刀111/111'/113'）与本刀 disjoint
- DC-3 校准线 ≥94,093（pin 31597693 口径）
