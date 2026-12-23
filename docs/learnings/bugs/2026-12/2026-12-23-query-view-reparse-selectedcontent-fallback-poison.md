date: 2026-12-23
modules: dom,engine
---

# 查询视图 re-parse 重施解析末 selectedcontent 回退面——视图与活树相悖的 JS 不可观察擦除

## 问题描述

customizable-select 语料 `selectedcontent-parser-removal-csp-strict-dynamic.html` 5 个 promise_test 恒红，报 `TypeError: Cannot read properties of null (reading 'parentNode')`（`getElementById("moved-*")` 返 null）。表象是「DCL 时刻 selectedcontent 子内容被静默清空」：MO 零记录、childNodes Proxy 陷阱零命中、innerHTML setter 零命中——擦除绕过全部 JS 可观察面。触发形态高度条件化：materialized 影根＋影内 script 元素在场＋影宿主在 select 子树内，三缺一则净。

## 根因分析

主进程并不存在「活树擦除」——被清空的是**查询视图文档**。链条三层叠加：

1. **序列化瞬态**：语料页 select 的 option 在源解析期被 adoption-agency 搬出 select 子树，selectedcontent 持 pop 时点克隆（克隆不入 id_map）。测试的重连操作使 cached html 快照落在「option 已离场、sc 仍持克隆」的瞬态形态。
2. **回退面重施**：`zero_dom` 每条 `parse_html`（含查询视图/渲染管线/selector 匹配全部消费方）解析末都跑 `initialize_selects` 回退面。对瞬态序列化 re-parse 时 pop 钩无从 fire（option 不在场），回退面按「无选中 option」**清空视图文档里的 sc**。序列化→parse→序列化保恒被破。
3. **live-first 发布**：渲染管线每次 render 以 `parse_html(cached html)` 全量重建 `cached_doc`（R100 slotmap 换代）并发布为 LIVE_QUERY_DOC——中毒文档坐上查询最高优先级供位。DCL 断言的 `querySelector`/`getElementById`（后者走 querySelector('#id') 同面）全部读自中毒文档，活树从未被动。

「script 在场」要件是瞬态序列化形态的副产物（影内 script 的调度/物化塑形了 cached html 快照落点），非擦除机制本身。

## 解决方案

- `parse_html_with_builder` 加回退面行使旗标（默认 true），新增 `zero_dom::parse_html_query_view` 入口：物化声明式根＋跳过解析末 selectedcontent 回退面。
- 活树序列化的三类 re-parse 消费方切至该入口：查询视图（`with_query_view_doc_mode`）、渲染管线（`render_html`/`render_html_animated` 的 cached_doc 构建）、selector 匹配（selector_match 全部 7 个 parse 点）。fresh markup 解析（文档加载/DOMParser/innerHTML 片段）回退面照常——那是它的本职域。
- pop 钩面在视图 re-parse 照常施用（option 在场时克隆行为与源解析一致）。

## 诊断手法（可复用）

- **活树擦除 vs 视图中毒判别**：擦除时刻向 sc `appendChild` 一个标记节点后重读——若 kids 只 +1 且序列化只剩标记（本刀 15u 探针 kids=1），**不能**证明活树被擦：视图包装的 appendChild 写进的是视图文档且视图缓存继续供位（kids 恒 1）。真正判据是排除一切 JS 面后的 native 侧插桩。
- **eprintln 抓 parse 通道谱系**：在 zero-dom parse 入口与 `initialize_selects`/`clear_children`/pop 钩打标，跑真实页从 stderr 相关联——A/B 两类 parse 通道（pop fire vs 回退清空）当场现形；再 dump `selected=false` 分支的 select 子树序列化，瞬态形态（双 moved-shadow、option 缺席）直接定谳。
- 排除清单法在「绕过 JS 可观察面」前提下的盲区：shim 全部写路径可排除，但**查询读路径的中毒**不属写路径——「读到的与活树不符」要先查供位文档（cached_doc/视图缓存），再查活树。

## 证据

- `/tmp/k522-real3.err`（本地证据，会话存档）：B 类 pass 的 `victim_subtree` dump——select 序列化含两个 `div#moved-shadow`、无 option。
- 目标页 8 测 5F→8P（刀k525，原号 k522 与 wptfyi-dom 流活跃席位撞号、未推前更名；`parse_html_query_view` 三消费方切换后 exit=0）。
- 相关：k510（selectedcontent 解析期出栈钩漏斗化——本刀揭示其回退面在 re-parse 域的越界行使）。
