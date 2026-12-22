---
date: 2026-12-22
modules: dom, engine/js_dom_shim
---

# 选择器语义修复须同查宿主解析面与 shim pending 兜底面

## 问题描述

刀k38392 slice-2 修复 attribute-case 判据页（css/selectors/attribute-selectors/attribute-case）注释形选择器与 attr case-flag 文法。第一轮只修 `zero-dom` query.rs 三站（preprocess 注释剥离、引号紧邻 flag、attr 值空白规则放行 flag）后，solo 判据页只翻 -182F，远低于同族 ~1,009F 的预期；standards-mode 的 CSS-attach 断言已 Pass，但同一选择器的 `with querySelector` 断言仍红，报 `selector didn't match ... got null`。

## 根因分析

查询语义有两层执行面，解析语义只修一层不够：

- **宿主通道**（静态元素）：shim → `__zw_query_all`/`__zw_query_match` → `zero-dom` `query_selector_all` → `cached_selector_chain` → `parse_selector_chain`（三个公开解析入口统一前置 `preprocess_selector`）——修 query.rs 即生效。
- **shim pending 兜底通道**（动态元素）：同步窗内 createElement/appendChild 的元素未入宿主查询视图，`querySelector`/`querySelectorAll` 走 part06 R3902b/R161/s81 等臂——用 **part05 `_parseCompoundOf`/`_parseAttrInner`/`_matchCompoundOf` 这套独立的 JS 选择器解析/匹配器**对 `_zwPendingAdded` 注册表自匹配。它与 query.rs 是两套实现，同病不同修：无注释剥离时 `[foo='BAR'] /* c */` 被当成多 token 解析成 `unsupported`，兜底臂直接跳过。

探针二分法（判据：同一页静态元素 vs createElement+appendChild 动态元素 × 注释形/flag 形选择器矩阵）可把 miss 精确归到通道：静态过、动态挂 ⇒ 兜底面；双挂 ⇒ 宿主面。

## 解决方案

- 语义级修复在共享入口单点做（query.rs 的 `preprocess_selector` 前置三个解析入口），宿主通道全链继承。
- shim 兜底面用同语义镜像修复（`_zwStripCssComments` 接入 `_parseCompoundOf` 入口＋`_parseAttrInner` 引号紧邻 flag 臂），注释剥离语义（css-syntax-3 §5.2：注释无 token、未闭合消费到 EOF、两侧 ident 连续字符插空格防合并）逐条对齐 Rust 侧，避免两通道判定分叉。
- 判据页验证必须覆盖两类元素（本刀 semantics 页全用动态元素，静态探针全绿会造成假完成）。
