---
date: 2026-12-20
modules: zero-engine, zero-dom, zero-webview
---

# DOM 内部同步重读必须晚于关系发布

## 问题与证据

k458 记录同一父节点出现 childNodes=0、children=2；WPT 清理循环因此不移除旧 form，旧节点累积并参与 owner 查询。k459 实际修复为 [ad865fa17a133da3fecfc7caa25b438a326187d2](https://github.com/leizongmin/ZeroWeb/commit/ad865fa17a133da3fecfc7caa25b438a326187d2)，将新增节点父链与 T84 锚缓存作废移到 `_zwHCLiveInvalidate` 前。

[固定账本](https://github.com/leizongmin/ZeroWeb/blob/6da4ed74abe5b29ad8fd6672d895d694c4d71357/docs/goal/wptfyi-html/master.md) 报告目标页 23P/77F→100P/0F，k117d 两个既有失败未恢复。本条是源码和历史结果复核，没有独立复跑，也不把 77 项计作新的修复成果。

## 根因

`_zwHCLiveInvalidate` 会同步收集子树、重读集合和解析派生关系，并非只设置 dirty 标志。旧顺序下，新增条目已进 pending 桶，但 `_zwNodeParent` 未登记；T84 merge 遇到缺 link 的条目便跳过，随后仍将已处理位置推进到整个 added 桶长度，固化不完整结果。

这是内部同步重读看见半发布状态；MO 的记录入队不等于用户 observer callback 已执行。错误因果链不能简化为“MO 提前通知”或一般性的 wrapper 身份错误。

## 已落修复与可复用约束

- 保留 k459 的 added 顺序：关系、批内锚和必要缓存失效先完成，再进入会读树的内部钩子。
- 缓存水位表示完整处理的连续前缀。未发布的依赖不能算作已消费；长度未变也可能发生重排、换锚或基底替换。
- removed 清链另按 move 语义核验：旧父清理不能删除已经建立的新父关系，旧值/邻居由本次变异记录保存。
- 稳定节点与集合身份独立于可丢弃的成员缓存；读取屏障不能通过执行完整 apply/render/MO flush 来补齐纯 DOM 语义。
- k117d 与其他 wrapper 域需要各自首次失败断言和来源链，不用症状相似替代归因。

后四项中的新增协议与验收仍是设计建议。当前 raw/query/JS overlay 分层、最新局部补偿以及分阶段迁移见 [完整研究](../../../research/research-zeroweb-dom-read-view-2026-12-20.md)；既有生命周期协议见 [RFC v0.5](../../../specs/js-dom-pending-apply-lifecycle-rfc.md)。

## 回归入口

保留初始 HTML 的静态 form 属性触发器、parser 创建空 div 父与 createElement/appendChild 插入路径；同步断言持有 childNodes/children 的成员、顺序、身份及清理循环，附 Text/Comment、move/replace/fragment、MO/CE 重入变体。完整目标页与相邻用例、源码/二进制/结果绑定及性能配对分别验收；不得把这些待执行方案写成已测结果。
