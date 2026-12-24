---
date: 2026-12-24
modules: engine, tests/wpt-runner
---

# iframe 文档 tag 查询零命中回落整页序列化，评论脚本赶不上默认超时

## 问题描述

morning.work 文章页的 Disqus 评论脚本在默认 5s product-smoke 预算内跑不完。
`#disqus_thread` 保持空盒，文档高度停在页脚之后。styleSheets 探针已经能命中
插入的 style，defer 丢弃计数也回到 0，评论 iframe 仍然没有被插入。

## 根因分析

detached / iframe 文档的 compound 查询走 `_queryTreeByCompound`。旧路径在
走查完成且零命中时返回空，调用方却把空结果当成“树查询不可用”，回落到
`detHtml` 序列化再交给 host 重解析。iframe 窗的 named property 未命中会反复
`getElementsByTagName('EMBED'|'FORM'|'IMG'|'OBJECT'|'iframe')`，每次 miss 都
重做整页序列化。

即使后来信任了完整树的 miss，走查仍对每个节点读 `outerHTML` 只为判断节点
能否序列化。`_zwMEl` 的 outerHTML 会序列化整棵子树，评论 iframe 的 miss
查询因此再次拖过脚本预算。head 子节点也不在 body `_tree` 里，只走 body 时
head 里的 script 会零命中，再次触发旧回落。

## 解决方案

走查完成时，零命中是合法结果，直接返回空数组。只有走查中止（树视图与序列化
分歧）才回落 JSON。完整性检查对 `__zwIsMEl === true` 的节点不再读
`outerHTML`。文档查询先走 `headEl` 再走 body `_tree`。`html` / `body` /
`head` 容器仍走 JSON 包装路径。

回归：`iframe_detached_tag_query_miss_and_head_order`。缺 `form` 的
`getElementsByTagName` / `querySelector` 返回空，head 的 `#hs` 排在 body 的
`#bs` 之前，后来插入的 form 能被再次查到。
