---
date: 2026-12-08
modules: zero-engine, zero-webview
---

# 纯记账变异批不得触发 serialize→reparse 往返

## 问题描述

刀233 每次查询页排 BindHandleToSel（纯记账）批后，initial-linefeed-pre 语料 5 P2F：`<pre>\n\nx</pre>` 的 live 内容 `\nx` 经 serialize→reparse 往返后变 `x`，前导换行丢失。

## 根因分析

`render_with_dom_mutations_persistent` 对非表单值批一律做 `doc.outer_html()` 快照→cached_html→批末全量重解析。HTML 解析规则丢弃 `<pre>` 首个换行而序列化器逐字输出不补回，往返固有有损。base 静态页无变异排队从不往返，故该有损潜伏至纯记账批使静态页首次触发往返才显形。

## 解决方案

- 批内全部为 BindHandleToSel（`all_bookkeeping_only`）时跳过快照与渲染分支——纯记账零渲染增量，不产生内容批次；webview 两侧 `script_batch_dirty` 同款不入脏账。
- 通用原则：序列化→重解析往返对解析敏感内容（`<pre>` 前导换行等解析规则特判）固有有损，任何只改记账不改内容的批都不得触发内容往返；混合批（含真实变异）保持既有路径。
