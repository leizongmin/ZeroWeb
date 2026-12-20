# RFC：JS-DOM pending-apply 生命周期（host apply 异步滞后与 JS 同步视图的边界收口）

**版本**: v0.5（2026-12-20：补充同步 DOM 读取视图、语义版本与分阶段验收；pa1–pa4 历史保持）
**日期**: 2026-08-30；最近修订 2026-12-20
**状态**: Draft（pa1/pa2/pa3-sel/pa4-lite 已 land；剩余 = parse-position 可见性深项[MutationObserver-document 余 2F，R388 定性合并——深结构挂账，非 goal DC 阻塞]；pa3 handle 域补全面无 driving Fail，speculative 保留）
**goal**: `docs/goal/archive/js-dom.md` M4 基线维护延伸（已知 Fail 深项同根归因）
**证据锚点**: `docs/goal/archive/js-dom/evidence/2026-08-30-r373-abort-domain-import.md`（parse-time 评估）/ `2026-08-30-r377-inserted-script-execution.md`（fused innerHTML 实验 + 探针）/ R371（replaceWith 重键 + 探针链）

> **2026-12-20 增量说明：** k459 已修复 form_attribute 的 77F，统一读取架构仍为待实施设计。§0–§3 保留 2026-08 的历史问题、边界和验证口径，不将其数字视为当前基线。后续按 [DOM 读取一致性研究](../research/research-zeroweb-dom-read-view-2026-12-20.md) 与本文 §5 推进；先保留 k459 及最新局部修复，再完善发布顺序、版本前缀和读取屏障。

---

## 0. 执行摘要

**问题**：shim 的 DOM mutation 经 `DomMutation` 队列**异步 apply** 到 host
（渲染权威），而 JS 侧同步视图靠**多层补偿机制**（pending 桶 / 移除标记 /
融合 childNodes / R309-R322 归并）追赶。三层已知 Fail（约 8 个 subtest / 3
文件）与一影子缺陷共享同一根因：**补偿机制各自为政，且其生命周期与
host apply 的代际边界（快照换代）不一致**。

**三类实证**：
1. **parse-time MO**（MutationObserver-document 3F）：解析器建树早于脚本
   执行——注册在文档中段的 observer 收不到「注册点之后」的解析插入 record。
   本仓架构整树解析完再执行脚本，解析与执行不交错（R373 备档）。
2. **fused innerHTML**（remove-next-sibling 剩余件）：sel 容器 pending 桶非
   空时 innerHTML 须从融合 childNodes 序列化；R377 实验实现后探针揭示
   `_childNodeList` 不剔除 sel 移除标记子（`_zwRemovedSels` 读时已空——清除
   链路未定位），实验代码已回退（零残留）。
3. **window-extends-event-target 2F**：window 事件路由是定制实现
   （`_globalAddEventListener`），非 EventTarget.prototype 继承——同一
   「JS 视图与 spec 结构不对齐」家族的另一种表现（转档观察，非本 RFC 范围）。

**方案方向**（待评审）：单一 **pending-apply 生命周期层**——
1. **代际令牌**（generation token）：每次 host apply 完成发布新代；补偿状态
   （pending 桶/移除标记/融合缓存）挂代，换代统一失效——消除「补偿状态比
   host 真相更旧/更新」的窗口。
2. **移除标记生命周期审计**：枚举 `_zwRemovedSels/_zwRemovedHandles` 的全部
   写点/清除点，标记清除必须与 apply 代际绑定（apply 后标记失效是**正常**语
   义，但失效时补偿视图必须同步重算——当前缺失这一联动）。
3. **parse-segment 回放**（可选独立片）：runner 侧按脚本文档序分段，
   host 报告段间 body 子树 delta，shim 合成 MO record 回放给中段注册的
   observer——不改解析架构即可服务 parse-time MO 用例的主要断言面。

**切片序草案**（每片独立 land、全量双路径 net≥0）：
pa1 移除标记全写点/清除点审计（零行为变化，产出清单）→ pa2 apply 代际令牌
（host 侧 apply 完成回调 + shim 换代钩子）→ pa3 融合 innerHTML 重落（依赖
pa1/pa2 的标记语义修正）→ pa4 parse-segment 回放（独立，可并行）。

**边界**：不动 host 解析架构（整树解析保持）；不动 native 路径；不改
`__zw_*` wire 协议（代际令牌新增一个轻量回调，不改动既有）。实验教训
（R377）：fused 视图实现前必须先落 pa1/pa2——补偿语义不修正，融合序列化
会基于错误前提。

---

## 1. 背景与实证细节

### 1.1 pending-apply 现状

shim mutation 面分两类：
- **wire 即时型**（`__zw_append_child` 等）：推入 `DomMutation` 队列，脚本
  turn 结束后统一 apply；
- **host 直调型**（`__zw_set_inner_html` 等）：部分直接改 host。

apply 后 host 发布新快照（`SetDomSnapshot`），shim 经 R358
`__zw_reset_pending_state` 清桶——但**移除标记（`_zwRemovedSels`/
`_zwRemovedHandles`）不在清桶范围**，也**没有与快照换代绑定的失效**。

### 1.2 R377 探针记录（remove-next-sibling 流程）

- `replaceWith` 前插 + `__zw_remove` + `_zwMarkRemoved` 后，
  `_childNodeList('#container')` 产物 `[target, b, span, span]` 全部
  `rm=false`（`_zwIsRemovedNode` 全 false）——标记在读时已空；
- 清除点未定位：`_zwUnmarkRemoved` 仅 4 处（appendChild 系的回插清除），不
  在本流程路径上；`__zw_reset_pending_state` 不清标记；
- 候选解释（待 pa1 审计）：R368 盖章使 b/target 获得双身份（sel+handle），
  某一 unmark 点以 handle 维度清了 sel 标记；或 `_childNodeList` 内部的
  identity 反查（R331）触发了标记外的路径。

### 1.3 影响面

- remove-next-sibling-during-replace-with（1F，fused innerHTML + 标记语义）
- parse-time MO 3F（pa4 可选面）
- 未来任何「同步视图 vs apply 滞后」新补偿逻辑（R309/R310/R322 模式的每个
  新增点都在累积跨代不一致风险）

---

## 2. 切片草案

| 片 | 内容 | 验证门 |
|----|------|--------|
| pa1 | 标记审计：全写点/清除点枚举 + 双身份（sel/handle）矩阵 + 清除点定位（探针法：标记表 Object.keys 周期 dump） | 审计文档（零行为变化） |
| pa2 | apply 代际令牌：host apply 完成回调 → shim 换代钩子（清标记 + 清桶 + 失效融合缓存，语义 = 「host 真相已更新，补偿作废」） | 全量 sweep net≥0 + R309/R310/R322 哨兵 |
| pa3 | fused innerHTML 重落：pending 桶非空时从 `_childNodeList` 序列化（依赖 pa1/pa2 标记语义） | remove-next-sibling 全绿 + innerHTML 哨兵（Range-mutations 全族） |
| pa4 | parse-segment 回放：runner 分段 + host delta + shim record 合成 | MutationObserver-document 3 断言面 |

## 3. pa1 审计结论（R379 落地，§1.2 勘误）

pa1 零行为探针轮（临时插桩 + 三轮递进探针，跑后 checkout 全量恢复）产出：

- **双身份矩阵**：sel mark 5 处（removeChild/replaceChild/remove/outerHTML/document
  级移除）+ **M6 缺失**（`replaceWith` sel 路径只 `__zw_remove(sel)` 无 mark——与
  remove 族不对称）；sel unmark 3 站点全在 part04 append/insert 路径；handle
  mark 4 处；工厂域 unmark 3 处**只清 handle 维度**（R368 双身份盖章后为潜在
  stale 源，未爆记录）。
- **§1.2 勘误**：探针实证 `_zwRemovedSels` 在 replaceWith 全流程**从未被写入**
  （sels=[] 全程）——不存在「清除点」，R377 的「标记在读时已空」是误读：b 经
  `querySelector` 返 handle proxy，其 remove 走 handle 维度；且 R377 插入期
  脚本钩子因 fragment 展开未随迁 text 子到 `_handleChildren` 而 **registry 空
  源 no-op**（script 从未执行、b 从未被 JS 移除）。Fail 实际形态 = innerHTML
  读 host 快照旧树（fused 序列化缺失，即 pa3 面向的缺口本身）。
- **pa2 设计输入**：`execute_script` 尾部 `apply_pending_shared_mutations` 三
  调用点均无 shim 通知（SetDomSnapshot 钩子只覆盖导航形态）；shim 侧换代语义 =
  标记表清空 + pending 桶清空 + 融合缓存失效（现有钩子体扩展）。
- **M6 补 mark** 随 pa2 或独立轻量小片 land（kill-switch 下零生产风险）。
- **pa3 前置修正项新增**：R377 钩子 registry 空源（fragment 展开随迁 text 子）。

详见 `docs/goal/archive/js-dom/evidence/2026-08-30-r379-pa1-mark-lifecycle-audit.md`。

## 4. 修订历史

- v0.5（2026-12-20）：新增 §5，区分语义发布、投影物化、宿主基底与渲染确认版本，补稳定节点身份、完整重放、无副作用读屏障、MO/live collection 边界及 P0–P4 验收。关联 k459、DOM k463 与 HTML k465（原 k463）的已落修复；仅文档设计，未新增运行时实现或性能实测。

- v0.4（2026-08-31）：pa3 sel 域融合 innerHTML @ R380 land（remove-next-sibling 52 轮 Fail 终端收口；handle 域补全面无 driving Fail 转 speculative）+ pa4-lite @ R387 land（**方案修正**：无需 host 分段 delta——shim 侧以 `document.currentScript`（R3258）为锚 + 融合 childNodes 视图合成解析积压 record[body 直下段、止于下一 script]；附带发现并修复动态 classic 脚本 appendChild 不执行缺口[spec prepare-the-script-element，源码读融合 textContent getter——textContent= 走文本注册表非 `_handleChildren`]）；R388 探针证伪「剩余 previousSibling 失败 = L2 身份域」——childNodes 条目本就 id-selector 且 proxy 同一，真实差距 = parse-position 可见性，MutationObserver-document 余 2F 与 removal 同根因合并挂账（深结构）。基线：MutationObserver 全族 136P/2F；dom/nodes 12791P/3F；全量 sweep 55808P/11F/16T。
- v0.3（2026-08-30 R379 续轮）：pa2 land——M6（replaceWith sel/handle 双路径补移除标记，
  pa1 矩阵缺失闭合）+ pa2a（`__zw_reset_pending_state` 清除移除标记）+ pa2b（新钩子
  `__zw_apply_generation_bump`：host `apply_pending_shared_mutations`/
  `apply_mutations_subset` 尾部调用，只作废标记表+融合基底缓存、**不动 pending 桶**
  ——identity 记账供后续同对象 re-append 消费）。A/B dom/nodes 12791P 净 +1、
  Fail 集合 5=5 恒等零回归；perf-gate 定向 26 指标全 PASS。
- v0.2（2026-08-30 R379）：pa1 审计落地——§1.2 勘误（「清除点」不存在，标记从未
  写入）+ 双身份矩阵入册 + M6 缺失定位 + pa2 设计输入齐备 + pa3 前置修正项新增。
- v0.1（2026-08-30 R378）：立项——R373/R377/R371 材料入册 + 探针记录
  （§1.2）+ 切片草案（§2）。切片分解待评审；pa1 审计可先行（零风险）。


## 5. 同步 DOM 读取与版本管理增量（v0.5，待实施）

完整事实、源码入口、方案比较与验收矩阵见 [DOM 读取一致性研究](../research/research-zeroweb-dom-read-view-2026-12-20.md)。初次研究基线为 `bd4ecb3b…`，主要源码增量复核到 `6da4ed74…`，提交整合基线为 `d60b702d…`；近期变更与标注更名见研究 §1.4，既有通过数不再次申领。

### 5.1 对既有 pending-apply 协议的补充

- pa2 的 host apply generation 继续表示基底更新/缓存生命周期；新增设计的 `published_seq` 表示在合法同步观察点已完整发布的语义前缀，不能用前者替代后者。
- 内部 `BaseView` 带 `checkpoint_seq`，公开读取经 `CurrentReadView`；JS overlay 只处理基底之后的连续后缀，同一操作对同一投影只生效一次。
- NodeKey 独立于 selector、当前 ownerDocument 和渲染重解析的临时 NodeId；保留 canonical wrapper、detached 节点与 creation realm，跨文档操作协调两边发布边界。
- `view_seq` 仅在连续重放完整成功后推进。部分写入后失败的投影必须失效/撤销或重建，不能保留旧游标直接重试，也不能用预算退避返回 stale 结果冒充当前 DOM。
- 日志记录提交时已解析的节点与关系变化；重放不重新解析请求字符串，不再次产生 MO、CE、脚本、网络或其他作者可见副作用。renderer 确认进度与语义读取进度独立，历史回收还须覆盖现有 handle 读回消费者。
- 读取屏障不调用完整宿主 flush，不触发微任务 checkpoint、MO 交付或布局；receiver 检查和参数转换按 Web IDL 顺序执行，转换后重新取得 context/版本。
- 每个合法同步重入边界保证父链、pending、锚和必要派生状态一致；MO 排队与 CE reactions 保留规范位置，不把整个 DOM API 改成不可重入事务。

### 5.2 分阶段实施与门禁

| 阶段 | 范围 | 完成条件 |
|---|---|---|
| P0 | 固定 k459 及最新局部修复；初始静态 form 属性＋parser 父＋handle 插入回归 | 目标页完整，已修行为保持，k117d 单独定位 |
| P1 | 内部同步重读发布顺序；T84 桶依赖 revision 与完整消费水位 | 未发布 link 不计入成功前缀；move/replace/fragment 不误清新关系 |
| P2 | childNodes/children/parent/first/last/sibling 闭合导航族 | 同版本导航不变量、双向关系、SameObject/live 契约成立；覆盖 plain/iframe/handle/selector 域 |
| P3 | 查询、ID/name、form owner、属性/文本/状态与稳定身份 | 同树范围与树序正确；旧 qSA 成员固定、新 qSA 新对象；adopt/GC 引用不失活 |
| P4 | 稳定语义节点存储与渲染镜像分离；日志压缩 | 语义可当前、渲染可滞后；回收不丢身份或重放消费者 |

P0–P4 是后续设计阶段，不表示已启动或验收。迁移初期可用保守全局版本保证正确，再按父节点/属性/文本等依赖细分；无 pending 的屏障检查可为 O(1)，查询、结果复制和大子树操作成本另计。

验收复用现有 [源码、产物与结果绑定门禁](../engineering/wpt-binding-gate.md)，按实际语料来源与 case/subtest 键对账；Chrome 差分、WPT、引擎恢复/生命周期测试和性能配对分别记录。新增设计未改写 §0 的历史边界：未来涉及 wire、parser 或 native 路由的具体实施，仍需逐阶段说明影响并验证。本文没有执行这些行为测试。
