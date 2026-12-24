---
date: 2026-12-24
modules: layout-engine
---

# 嵌套浮动后的空 cleared 兄弟没有把父级 auto 高度撑到浮动底

## 问题描述

Disqus lounge 的 `.nav` 用 `::after { display:table; clear:both }` 包住
`float:left` / `float:right` 的 tab。浮动在非 BFC 的 `ul` 里，nav 自己没有
直接 float 子。空 cleared `::after` 已经落到浮动底 48，但 nav 的 auto 高度
仍停在清浮动前的 taffy 高度。nav 没有长到 50 时，评论 iframe 测到的页面
高度会少一截。

## 根因分析

`adjust_float_positions` 的 empty-clearance containment 旧门只在容器有直接
float，或 adjoining clearance 已经跑过时进入。嵌套浮动把 clearance 传到
没有直接 float 的祖先时，`had_empty_clearance` 为真，父级高度却不扩张。

后来把这条门打开后，nav 长高了，header 和后续兄弟仍按 taffy 旧高度排列。
containment 撑高只写在 clearance 容器自身。把增量记到所有 empty-clearance
扩张上，又会在 sibling-shift 已经收回后续兄弟之后再推一次，
`test_sibling_shift_after_clearance_containment` 的 gap 变成 100。

## 解决方案

containment 门改为：有直接 float，或 adjoining clearance，或
`had_empty_clearance`。只有“没有直接 float 且 adjoining clearance 没跑”
的这次新扩张，才把 border-box 增量写入 `clearance_extent_growth`。
`grow_ancestors_after_clearance_expansion` 在
`shift_siblings_after_clearance_containment` 之后消费该增量，同步祖先
auto 高并下移后续 in-flow 兄弟。

回归：`clearfix_after_nested_floats_grows_parent_to_float_bottom`、
`clearfix_table_after_nested_floats_grows_parent_to_float_bottom`、
`clearfix_growth_propagates_to_header_and_following_sibling`。已有
clearance / sibling-shift 用例保持原期望。
