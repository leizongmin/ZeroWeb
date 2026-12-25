---
date: 2026-12-26
modules: engine
---

# bulk 整替写点与增量写点共享同一失效契约

## 问题描述

declarative-shadow-dom-opt-in.html 的 XHR face（`XMLHttpRequest` + `responseXML` + `document.open()/write()` + 声明式 shadow DOM）恒 Fail：`assert_true: Unable to locate content`。写前查询正常、写后同一查询返回的 template `content` 视图恒空，而 DOMParser / createHTMLDocument / 首次解析（无写前查询）各面全部正常。

## 根因分析

js_dom_shim 的元素级查询路由依赖挂在查询根上的真节点身份索引 `_zwNodeIdx`（键含 outer 序列化），首查询时构建。结构变更写点的失效契约由 `_zwMElQIdxInvalidate`（沿父链上溯清索引与包装缓存）承担——但该调用只覆盖了增量写点（append/remove/setAttribute/insertAdjacent），**两个 bulk 整替写点 `_zwInnerHTMLSet` / `_zwTextContentSet` 整替 childNodes 后漏失效**。

失效链的下游形态：写前查询建索引 → `innerHTML=` 整替树 → 写后查询键（重建树形）对陈旧索引恒 miss → `_zwMWrapCached` 回落新建 `_zwParseEl` 包装 → 包装的 `info.outer` 来自查询源序列化（`_zwMOuterHtml` 故意把 template 子序列化为空元素形态，contents 不入查询源）→ `tmpl.content` 视图空。这解释了为什么「写前是否查询过」是唯一开关：没有写前查询就没有陈旧索引，回落路径不触发。

## 解决方案

两个 bulk 写点各补 `_zwMElQIdxInvalidate(node)`（刀k555，+11/-0 仅 part03.js）。

**避免方式**：给结构变更路径新增缓存/索引时，失效契约必须按**写点全集**对照审计——增量路径（append/remove/insert）有失效不等于契约完整，replace-all 类 bulk 写点（innerHTML/textContent/outerHTML 整替）与增量写点共享同一契约，逐写点核对而非逐 API 类别推断。本仓后续新增任何整替 childNodes 的路径（如 insertAdjacentHTML 变体、setHTMLUnsafe 面）同样适用。

**诊断签名**：怀疑查询索引陈旧时，身份 instrumentation 探针直接钉面——`Object.getPrototypeOf(n).constructor.name === '_zwParseEl'` ＋ `parentNode === null` ＋ outerHTML 长度等于剥 template 查询源长度，三者共现即为 wrapper 回落；配合 write-first 对照（先写后查，无陈旧索引）单变量定谳。修后判定看三点：proto 回真元素原型、parentNode 恢复链位、template content childNodes 数恢复。
