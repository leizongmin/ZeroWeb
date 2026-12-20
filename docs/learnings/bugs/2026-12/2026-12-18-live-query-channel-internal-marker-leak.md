---
date: 2026-12-18
modules: engine
---

# live 查询通道会把 pipeline 内部标记泄漏进页面可见面

## 问题

`__zw_attr_names`（Element.getAttributeNames 回调）在 a030ddf0f 改经 `with_query_doc_live_aware(..., live_ok=true)` 直读 live doc 后，css-align abspos 62 个翻转页整带塌方：対端口径 Pass 232→4，每页固定多出 2 条「data-zw-pseudo is a valid data attribute」失败。

## 根因

live doc 与快照 doc 的属性域不对称：渲染管线运行期会向 live doc 直注 `ZW-PSEUDO` wrapper 及其 `data-zw-pseudo` 内部标记，这些工件绕过 journal 与 cached_html 同步，快照域恒不可见。live 直读把内部标记喂进页面可见的 `getAttributeNames()`；而 `check-layout-th.js` 的 `checkDataKeys()` 对枚举出的每个 `data-*` 名按固定白名单（validData 22 项，不含 data-zw-pseudo）`assert_true` 校验——白名单断言只对**枚举到**的名字触发，内部标记一旦泄漏即翻红。排除法要点：若怀疑「live 缺某属性导致校验失败」，先核失败消息形态（白名单形 vs 缺失形），两个方向的域不对称症状相反，勿凭直觉定叙事。

## 解决方案

页面可见面的属性/子树读通道一律走快照域（`with_query_doc`，键=html 文本、QUERY_REPARSE 缓存复用解析，无逐次 parse 开销）；`live_ok=true` 通道只允许用于页面不可见的内部判定。修复时用控制反转臂账（同一 commit 摘一行 vs 原样对比）做最强归因，配合父锚基线闭合环境差异（不同 worktree 语料 vintage 会调节塌方幅度，不改变机制判定）。审计面：`with_query_doc_live_aware(live_ok=true)` 其余调用点若无观测回归不必同批改，但新增页面可见面回调时禁用 live 通道。
