# ZeroWeb DOM 读取一致性：k459 之后的发布顺序、统一视图与版本边界

日期：2026-12-20（Asia/Shanghai）。初次研究基线：`bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a`；主要源码增量复核基线：`6da4ed74abe5b29ad8fd6672d895d694c4d71357`；提交整合基线：`d60b702d110e67882c7281cfdd16a39407e946e4`。除 §1.4 的增量核对外，源码事实和引用保留初次基线。本文为方案与验收设计；本次仅提交文档，没有修改运行时实现，没有构建或运行 Chrome、WPT、ZeroWeb，没有新增性能实测。

## 并行实施入口

- 现有协议：[JS-DOM pending-apply 生命周期 RFC](../specs/js-dom-pending-apply-lifecycle-rfc.md) v0.5；本文细化同步读面和语义版本，不取代既有 pa1–pa4 的历史结论。
- 先做 §5 的 P0/P1：保留 k459 已有修复，补原触发条件的常驻回归、同步重读发布边界与 T84 完整消费水位；再按 P2–P4 扩展。阶段均为建议，未认领为已实施。
- 先核对 §1.4 的最新局部修复，再对照 §7 的 Chrome/WPT/引擎矩阵；目标用例、邻域和性能证据分别记录。
- 任务状态与认领以 [HTML 控制面](../goal/wptfyi-html/master.md) 和 [DOM 控制面](../goal/wptfyi-dom/master.md) 为准。

## 阅读说明

| 标记 | 本文中的含义 |
|---|---|
| 源码事实 | 在固定提交的源码或变更中直接核对到的内容 |
| 仓库报告 | 项目账本记录的历史测试结果；本次未独立复跑 |
| 规范要求 | WHATWG DOM/HTML、Web IDL 与 CSS Selectors 的公开契约 |
| 设计建议 | 本文提出的接口、版本模型、实现顺序和验收条件，尚未实施 |
| 待验证风险 | 静态路径或规范比对暴露的候选问题，尚无本次运行证据 |

## 执行摘要

**先更新问题状态：k458 的 77 项 form_attribute 失败已在 k459 修复。** 实际修复提交为 `ad865fa17a133da3fecfc7caa25b438a326187d2`，把 childList 新增节点的 `_zwNodeParent` 登记与 T84 锚缓存作废提前到 `_zwHCLiveInvalidate` 之前；代码改动为一个文件 +11/−1。初次基线的 HTML 账本报告该页由 23P/77F 变为 100P/0F，k117d 两个既有失败仍未恢复。[S01][S02][S03][S24]

建议保留这项修复，后续按两层推进：

1. **近期：明确发布顺序。** 所有可能同步读树的内部钩子，只能在父子关系、pending 条目与依赖版本一致后运行；T84 不能把尚未准备完整的条目记为已消费。
2. **架构：公开读取统一经过 CurrentReadView。** 迁移期继续使用已有基底与增量机制，但明确谁已经包含哪些操作，保证只合并一次；最终让稳定语义节点存储承载身份与当前状态，渲染独立消费变异。

读取屏障负责“读之前补齐语义状态”。它不排空微任务，不交付 MutationObserver，不触发布局，不重跑自定义元素反应。实时树与增量重放是后端选择，屏障是两者都能使用的一致性协议。

现有 `with_query_view_doc` 不是完整当前 DOM：它有明确的重放排除项，且存在预算退避返回旧视图的分支。不能仅把 childNodes 改接这个函数，也不能把现在的完整宿主 flush 放进 getter。[S05][S06][S07]

> 来源说明：修复与读链为源码事实；100P/0F 为仓库报告；推荐架构与阶段划分为作者设计。

## 1. 基线、修复与尚未解决的问题

### 1.1 版本分开记录

| 时点 | 可核对结论 | 对本次方案的意义 |
|---|---|---|
| k458，`8bdd58ae…` | 诊断记录出现 `childNodes=0`、`children=2`；清理循环未执行，旧 form 累加，getter 命中旧对象 | 证明不同读取路径的可见性分歧足以造成表单失败；不等于一般性的 wrapper identity bug |
| k459 修复，`ad865fa1…` | added 父链登记和 T84 锚作废移到失效重读之前，removed 清链位置保持 | 最小有效变更是共享发布顺序，而不是 form getter 特判 |
| k459 收账，`fc919d8f…` | 账本报告单页双臂两轮 23P/77F→100P/0F；semantics 全量腿 F2P=77、P2F=0 | 是既有修复证据，本次不能再次申领 +77 |
| 初次研究基线，`bd4ecb3b…` | 已包含上述修复；k117d 两红仍挂账 | 架构方案应在已修状态上继续设计 |

账本对 syntax 全量腿仍记录负载窗口和净窗复验事项，不能把“目标页全绿”写成“所有套件已无回归”。本次也未取得 k458 已删除的探针原文件或原运行临时目录中的原始产物；数字来自提交与账本，源码路径由本次独立核对。[S01][S02][S03]

### 1.2 k459 实际堵住的时序

旧路径中，失效处理会同步触发子树收集、form-owner 解析和集合重读。重读进入 `_zwOverlayPendingChildNodes` 时，新增条目已存在，但其 `_zwNodeParent` 尚未发布，于是 `!link` 分支跳过该节点。随后 `_oc.ai` 仍被推进到 `bucket.added.length`，缓存把尚未正确合并的条目当作已经处理。后续读取即使父链存在，也可能继续命中这份空结果。[S03][S04]

k459 改成先建立新增节点的父链、批内前后锚并作废旧锚缓存，再执行 `_zwHCLiveInvalidate`。这解释了为什么只调整顺序就能恢复 WPT 的清理循环，也说明“每次 getter 重新全量读取”不是修复该目标所必需的条件。

这里的重入首先是**内部同步重读**。`_mo_deliverToId` 构造记录、入队并安排微任务，不直接调用 MO 用户回调；真正调用 observer callback 的是后续 flush。不能把 k459 描述成“MO callback 提前执行”的修复。[S03]

### 1.3 静态检查发现的后续核验点

| 位置 | 初次基线源码观察 | 建议处理 |
|---|---|---|
| part01 `_mo_notify` 前部 | `_zwFormNamedStructHook` 在 k459 新增父链登记之前，可能继续走 form owner/childNodes | 作为发布顺序审计点；先增加针对性行为用例，不能声称已复现故障 |
| part05 `_recordHandleChild` | 更新 `_handleChildren` 后先刷新 held live NodeList，普通节点父链登记更晚 | 内部刷新也须遵守一致发布边界 |
| part04 `appendChild`、R371 `replaceWith` 等 | 存在早于总汇流点的刷新或失效路径 | 按实际调用链审计；不能机械复制 k459 几行 |
| part05 live NodeList 表 | 超过 512 键时会清空 identity/sync 表，另有跨导航 handle 复用 FIXME | 验收已持有对象在容量清理与导航后的身份和更新行为 |
| part03 `_zwCeFormById117` | 先排除非 FORM 再匹配 ID；还存在向全局文档补查的路径 | 与规范的同树 first-ID-element 规则单独比对；不是 k117d 根因定论 |

`form_assoc_owner_lifecycle_k117d` 与 `internals_form_domain_k117d` 的当前测试覆盖解析创建的 FACE（表单关联自定义元素）、form 属性/目标 id 修改、移除、容器清空、labels 和异常域。它们没有调用 replaceWith；仅凭“R371”标签不能把两项失败锁定到该分支。下一轮应记录最先失败的断言、实际值和 wrapper 来源，再决定补哪条路径。[S08][S09][S12]

> 来源说明：本章时序来自固定源码与 k459 diff；通过数字是仓库报告。后续风险均为静态候选，未作故障复现。

### 1.4 文档落库前的最新 main 复核

从初次基线到 `6da4ed74…` 共新增 6 个提交，变化限于 part01/03/05/18 与两份 goal；Rust callback、query replay、版本和 pipeline 路径未变。本方案的架构结论仍适用，但不能把以下已落变化继续列成待实现：[S35]

| 已落变化 | 固定来源与可核对事实 | 对本方案的影响 |
|---|---|---|
| DOM 流 k463 live-document | `c24fa2001…` 为 `_zwMEl` 和 `_zwIframeCreateElement` 补 children/firstElementChild/lastElementChild/childElementCount，从 childNodes 过滤 Element；另补 open/close readyState 与 body 替换。账本报告真页 6P/3F→9P/0F、全量腿 GONE-F=6/NEW-F=0 | 已有局部同源派生，应复用；新增 children getter 每次构造 Array，稳定 HTMLCollection/SameObject/持有集合更新仍需独立核验。P2 必须覆盖这两个 wrapper 域 |
| HTML 流 dialog（原 k463，现 k465） | `3d77320d…` 在关闭核心和属性直写关闭路径补 `_zwAttrInstanceRemoveKey(key, 'open')`；账本报告 corner-cases 1P/29F→29P/1F、家族 F2P=28/P2F=0 | 属性实例缓存与 host/live/collection 也要纳入同一发布契约；不重复申领这 28 项，不把余 1F 写成已修 |
| DOM 流 k464 safe setHTML | `d1664e06…` 为无 sel/handle 的 receiver 补 sanitizer 路由；账本报告 positional-methods 479P/1F→480P/0F | 统一写入口审计要包含 IDL stub/plain receiver 路径；不能再把此路由缺席当作当前事实 |

以上结果均为仓库报告，本次仅核对 diff 和账本。原复核基线中 HTML 与 DOM 两条流均使用 k463 标签，本文使用完整提交锚消歧。提交整合时又纳入 `1d9e416b…` 的 Range 研究文档和 `d60b702d…` 的对话框标注更名：后者将 HTML 流改称 k465，part01 的两处源码变化仅为注释标签，不改变上述修复逻辑。两份控制面与文档索引保留并行新增入口。[S41] 最新账本仍保留 k459 时 k117d 两项未收复的记录，本次增量没有对应修复或新的定点复跑证据；CE newtarget 的新认领是当前并行工作，不作为本文新增已修成果。[S36][S37][S38][S39][S40]

## 2. 当前读取与版本机制：哪些可以复用

### 2.1 Rust bridge 与 JS wrapper 的可见性规则

| 入口或机制 | 当前行为 | 统一读取时必须处理的问题 |
|---|---|---|
| `__zw_child_nodes` | 父在 raw/live 文档中存在时直接读；父缺席才回落 query view | “有父、缺新子”与“父本身不存在”走不同规则 |
| `__zw_element_children` | 走 `with_query_view_doc` | 与 childNodes 的宿主基底可能处于不同进度 |
| `with_query_view_doc` | 主要重放 InsertAdjacentHtml；不完整包含 handle、移除、inner/outerHTML 等 | 只是与 JS 补偿层合作的投影，不可直接认证为完整当前 DOM |
| `attr_fresh` 模式 | 对 qSA/matches 加属性重放，仍排除 id/name | 必须联动查询身份、改名、重复 id 和旧属性捕获 |
| JS pending overlay | 合并新增/移除、锚位置、handle/selector 反链等 | 宿主如果已应用同一变更，JS 不能再应用一次 |
| 新增 plain MEl / iframe own getter（§1.4） | children 从自身 childNodes 过滤，first/last/count 经此结果派生 | 已局部同源；新增 getter 每次新建 Array，需补 SameObject/live HTMLCollection、item/namedItem 与品牌验收 |
| removed wrapper 读取 | 部分通道借助旧快照维持被移除节点的可读性 | 应迁移为“节点脱离树但仍存活”，不能让旧快照继续参加当前树查询 |

Rust callback 路径见 callbacks.rs；它们不能外推为所有 JS wrapper 的访问路径。JS 基底/overlay 与最新 factory own getter 分别见初次源码和 §1.4 的增量提交。[S04][S05][S36]

### 2.2 已有基础应保留并明确语义

- `ViewDocKey` 已包含 DOM Arc、mutation Arc、队列长度、drain 代际、view 代际，以及增量续段条件；保留 Arc 引用能避免单纯指针地址复用造成的误命中。
- `MUT_APPLIED_CURSOR` 已表达宿主应用的前缀，防止从 0 重放已进入快照的操作。
- `DOM_VIEW_GEN` 与 `MUT_DRAIN_GEN` 已分别保护快照原地更新、队列清空后长度复用。
- `Document::instance_id` 区分不同解析实例；`content_rev` 当前覆盖结构与属性，文本 setter 不推进它。
- `mutation_version()` 在非空批 apply 后才增长，因此不是脚本同一调用栈内写完即读所需的版本。[S05][S10][S11]

新设计不必抛弃这些机制。需要新增的是**可见性与身份的明确契约**，然后逐步把队列下标、注册次数和解析实例代际降为实现细节。

### 2.3 两个不能直接复用的路径

第一，`apply_pending_shared_mutations` 还会建立 CSS transition 基线、处理 StyleFlushBarrier、渲染/重解析、合并 handle、刷新布局以及执行 generation bump 脚本，并已有防递归 apply 的守卫。因此它不能直接成为 `childNodes` getter 的读取屏障。[S06]

第二，当前 pipeline 的结构更新仍可能 serialize→parse，并用 selector/marker 重锚 handle。源码明确写出文本等没有唯一 selector 的 handle 无法完全依靠这种方式恢复。长期权威语义树的寿命必须独立于渲染重建；不能简单把现在的 cached_doc 宣布为唯一权威树。[S07]

此外，query replay 当前忽略 `apply_dom_mutations` 的返回错误，随后仍可缓存新 count；预算耗尽时也可能服务旧视图。明确标注 stale 可以防缓存污染，却不能使旧数据符合公共同步 DOM 契约。[S05]

> 来源说明：本章为源码事实；关于迁移边界与不能直接复用的判断，是依据调用副作用和可见性覆盖所作的设计推论。

## 3. 三种方案比较与推荐组合

| 方案 | 一致性的前提 | 复杂度与收益（推演，非实测） | ZeroWeb 的适用位置 |
|---|---|---|---|
| 实时权威树 | 所有写入口同步更新同一个稳定语义节点存储；渲染不能销毁其身份 | 写入承担局部关系/索引维护；拓扑读取直接；迁移成本最大 | 长期目标 |
| 增量重放/覆盖层 | 基底有准确前缀；操作覆盖完整；稳定 NodeKey；每条操作对每个投影只生效一次 | 无新增写入时版本检查 O(1)；首次读支付新增操作 Δ 的物化成本；复杂查询成本另计 | 适合现有日志架构的渐进路线 |
| 读取屏障 | 明确要求的已发布序号；投影未完整达到该序号不能返回“当前”结果 | 无 pending 为 O(1)；有 pending 的成本由后端决定 | 从近期开始建立，配合前两者 |
| 每读整树解析并重放全部历史 | 仍需解决身份、旧节点和副作用 | 交替写读容易反复支付整树与历史成本 | 只适合调试 oracle，不作为生产方案 |

三者不应被当作互斥选项。推荐组合是：**稳定身份＋统一 CurrentReadView 接口＋增量语义物化屏障；随后把常用语义结构逐步改为写入时实时维护。**

Δ 表示待处理的增量工作，并非每条日志固定 O(1)。一个子树替换、fragment 插入或跨文档 adoption 仍可能处理 K 个节点、字符串载荷和受影响索引；目标是消除重复整树解析与历史重扫，不是抹去操作本身的必要成本。

Blink 的固定源码可作为机制参考：`ContainerNode::ChildrenChanged` 增长 DOMTreeVersion，并触发 NodeList 缓存失效；失效路径按变化种类作短路。它支持“全局正确性版本与局部缓存失效可以并存”这一工程方向，不提供 ZeroWeb 的性能收益证明。[S17]

> 来源说明：方案表与复杂度是作者设计推演；Blink 行为是源码事实，不移用外部性能成绩。

## 4. 统一语义视图与版本管理

本章是设计建议，名称用于表达职责，不要求按示例一次新增全部类型。

### 4.1 公开读取契约

任一公开 DOM 读取应取得一个 `CurrentReadView`，其中包含文档/树范围、当前已发布语义序号和可解析的稳定节点身份。在没有中间作者脚本重入的同一次内部读取中，所有子查询使用同一份视图。

```mermaid
flowchart TD
    W["DOM 写入入口"] --> P["发布完整节点状态与版本"]
    P --> V["CurrentReadView"]
    V --> N["导航与 live collection"]
    V --> Q["选择器与表单关联"]
    P --> J["带序号的变异日志"]
    J --> R["渲染镜像"]
    P --> M["MutationRecord 队列"]
    M --> D["微任务交付"]
```

图为作者设计，只表达状态来源与消费关系；MO 记录排队、自定义元素反应和同步步骤仍按各算法原有规范位置执行，不由图中的箭头重新排序。

统一是**同一状态、同一版本、同一身份与树范围**，并不要求所有 getter 调用同一个遍历算法：

- `childNodes` 读取当前直接子节点；`children` 是同一序列的 Element 过滤。
- first/last、parent、sibling、contains、isConnected 共享相同边关系，不能各自选择 raw 或 pending 规则。
- qSA、getElementById、属性匹配与 form-owner 查询读取同一语义状态，但保持各 API 的范围、筛选和排序规则。
- 文档、ShadowRoot、DocumentFragment、template.content、detached 树分别保留实际 root；不能为找不到的节点盲目回退到全局 document。
- 移除节点的属性和后代仍从该节点的当前状态读取；它不再是旧连通文档查询的成员。

底层必须保留显式的 `BaseView`，只供迁移期 overlay 使用。返回基底时携带其已包含的序号；公开 getter 只接受已完成合并的 `CurrentReadView`。将现有 callback 全部改成“当前视图”，同时保留 JS 再次合并，会造成重复插入。[S04][S05]

### 4.2 稳定 NodeKey 与文档身份

推荐 NodeKey 为独立稳定 ID，或 `(allocation_arena, slot, generation)`。selector、nth-child 位置、id 属性、当前 ownerDocument、解析临时 Document 的 NodeId 都不能单独承担节点身份。

需要明确区分：

| 对象或标识 | 可以改变什么 | 必须保持什么 |
|---|---|---|
| DOM 节点 | 父节点、文档所有权、属性、连接状态 | 节点身份；adopt 后仍是原对象 |
| 渲染/查询临时镜像节点 | 本地存储位置、解析实例 | 映射回相同 NodeKey；本地 NodeId 不跨镜像使用 |
| JS wrapper | 内部寻址提示和缓存内容 | 同一可互相比较的包装域内，已有 wrapper 的 `===`、expando、listener 和品牌 |
| 文档状态 | 内容、checkpoint、发布序号 | 文档实例身份不由桥重注册次数替代 |
| live collection | 成员和缓存依赖版本 | `[SameObject]` 适用属性返回的集合对象身份 |

adoptNode 只迁移所属文档/树范围，不按新的 ownerDocument 重造 NodeKey 或 wrapper。creation realm 在节点创建时确定；即使节点尚未暴露给 JS 就被 adoption，也不能到首次包装时再按新的 ownerDocument 选择 realm/prototype。多隔离 world 的包装策略应遵循现有 VM 边界；不能把“目标文档不同”误当成创建第二个可观察同节点对象的理由。[S14][W09]

迁移初期可以先将现有 handle、selector、plain wrapper 作为 NodeKey 的别名映射。已经暴露给页面的对象不能在查询时偷偷换成另一个 wrapper；按节点创建/首暴露边界逐族统一，保留旧对象，查询结果复用 canonical wrapper。历史跨族差异要求单独的兼容验收。[S31][S32]

别名映射不能把已经对外暴露的两个 JS 对象事后变成同一个 `===` 对象，也不能无损合并它们各自的 expando。唯一包装应从新文档或节点首次暴露的明确边界生效；历史已发生的身份分裂列为既有差异，不承诺通过重定向表原地消除。

### 4.3 建议的版本字段

| 字段 | 语义 | 不应拿来替代它的现有值 |
|---|---|---|
| `context_id` / `document_key` | 当前脚本环境与文档实例隔离 | 进程级共享计数、selector、仅线程号 |
| `published_seq` | 已完成、允许公开读取的语义操作前缀 | 仅在宿主 apply 后增长的 mutation_version |
| `view_seq` | 某个语义投影完整物化的前缀 | “遍历过”的日志长度或跳过失败后的 count |
| `checkpoint_seq` | 快照实际包含的完整前缀 | Arc 是否换地址、快照采样时间 |
| `renderer_seq` | 渲染消费者已确认的前缀 | DOM 当前可见性版本 |
| `journal_first_seq` | 日志压缩后仍可重放的第一个绝对序号 | 可被 clear/splice 复用的 Vec 下标 |
| `child_rev(parent)` | 该父的子成员、次序、锚关系变化 | 文档内所有无关属性变化 |
| `attr_rev` / `text_rev` / `state_rev` | 属性、字符内容、运行时值/伪类等依赖 | 只覆盖结构和属性的 content_rev |
| 树范围/ID 索引版本 | form、id/name 查询与树序变化 | 单纯“是否发生属性写”标志 |

第一阶段允许查询缓存保守依赖 `published_seq`；正确后再细分局部版本。不要一开始就实现复杂依赖图，但也不要声称一个现有 content_rev 已覆盖所有读面。

序号在内部使用 u64 或等价不透明 token；若穿越 JS 边界，使用 BigInt/双字 token 等不会越过安全整数精度的表示。计数与缓存归属应一致：同一线程多个 WebView 也须由 context/document key 区分，其他文档的变异不能重装本页 wrapper。项目已有进程代际污染线程局部状态的历史教训。[S34]

`document.open`、innerHTML 或快照刷新属于内容/基底变更，不应因此自动宣告“所有既有 Node 对象变成新身份”；确实创建新 Document/realm 时才分配新实例标识。旧树中仍被引用的节点继续按其自身生命周期存活。

### 4.4 重放前缀与只应用一次

对一个已发布序号 C 和完整基底 S，逻辑关系为：

`CurrentView(C) = apply(Checkpoint(S), Journal(S, C])`

checkpoint 的内容和 S 必须成对发布。每个投影单独保存自己的 view_seq；同一操作可以分别进入语义投影和渲染投影，但在同一个投影中只能生效一次。宿主已经应用到 S，JS overlay 必须从 S 之后开始；不能用“同 id 已存在”猜测是否已经执行，因为重复 id 本身是合法可观察状态。[S05]

完整语义投影应覆盖 create、insert/move/remove、fragment flatten、replace、inner/outerHTML、Text/Comment/CharacterData、属性/命名空间、adoption、shadow/tree scope，以及影响 DOM 查询的运行时状态。HTML 字符串不是完整 checkpoint：监听器、expando、dirty value、detached 节点、自定义元素状态等都不能通过重解析字符串恢复。

语义日志保存提交时已经确定的 NodeKey、父/锚关系及新节点数据，而不是再次执行 DOM API 请求。参数转换、目标查找、HTML 解析与作者可见算法只执行一次；innerHTML 提交后应输出带稳定新节点身份的替换增量。原始 selector/HTML 可作为诊断字段保留，不能充当可重复执行的语义操作。

跨文档 adopt/insert 需要协调原文档关系与索引、新 ownerDocument、目标文档关系与索引。可用同 agent 单调序列，或多文档提交 ID 加各文档序号；到达合法内部重读/作者脚本边界前，受影响读面必须达到该规范步骤的共同一致点。不能独立发布互相矛盾的半边状态，也不要求把整个高层 API 包成不可重入事务。

增量物化只执行状态变更，不重复产生 MO 记录、CE reactions、网络加载、脚本执行或全局 identity 登记。当前 applier 在尾部仍有 adopt/版本等副作用，未来应抽出明确的纯投影模式，不能只因复用了同一个 apply 函数就假定安全。[S11]

### 4.5 错误与压缩规则

只有连续操作全部成功并满足该投影的覆盖契约，才能推进 view_seq。缺少目标 NodeKey、未知操作或半更新都不能作为成功的空结果缓存；也不能将旧数据打上新版本。

若原地重放到一半失败，该投影立即标为 invalid，禁止继续读取或从旧 view_seq 直接重试，否则已成功的前半段会被重复应用。应撤销部分写入，或丢弃投影从可信 checkpoint 重建；暂存投影成功后整体发布也可。分段发布时，每一成功段的状态与游标必须同时提交。

恢复应优先从仍可信的语义节点存储或保真 checkpoint 重建，并保留节点映射。若内部无法完成当前读取，测试/诊断必须暴露故障；生产实现须明确恢复策略，不能静默回退旧 DOM，也不应随意新增不符合 Web API 契约的异常作为长期方案。

日志回收的前提是：所有仍需要该段历史的消费者都有独立确认进度，或已将历史状态转存为持久的当前节点状态。当前 handle getter 还可能查全史，因此不能只看 renderer_seq 就删日志。MO 记录队列独立持有记录字段与节点引用；`takeRecords` 不改变语义重放游标。[S05]

> 来源说明：本章字段、接口和生命周期划分为作者设计；对现有机制的限制来自源码，对对象语义的要求来自规范与 WPT。

## 5. 发布顺序和读取屏障的最小落地方案

### 5.1 写入有明确的一致边界

建议把目前 `_zwHCLiveInvalidate` 混在一起的职责逐步拆开：

1. 按各接口规定顺序验证 receiver、检查调用并转换参数；捕获本次操作需要的旧值、旧邻居、原父与记录信息。参数转换可能执行作者代码，转换后重新确定本次读取/写入使用的最新状态。
2. 在不调用作者脚本的内部阶段，完成真实父子关系、源/目标父列表、pending 载荷、锚和必要索引的更新；将相关缓存标为失效。这个阶段避免通过公开 getter 重新发现正在更新的关系。
3. 发布该规范步骤的序号。被这个序号认证的读面所需派生状态，必须已经更新，或已正确失效且可无副作用求得；不能认证一个父链已新、form owner 或 ID 索引仍旧的状态。
4. 按规范原定步骤排队 MO 记录、执行必要同步算法、处理 CE reactions 或进入作者代码。会产生 CE 等副作用的同步算法仍在原变异位置执行，不能延迟到 getter 的纯读取屏障。每个可观察边界均须满足第 3 步契约。
5. 作者代码重入后可能继续移动/移除节点；返回外层时重新核对版本，不能把外层早先保存的状态覆盖回去。

这不是把整个高层 API 强行做成一个不可观察事务。append/replace/fragment、脚本插入、focus、CE 等算法有各自合法的同步回调位置；每次可能进入作者脚本之前都要达到一致边界。MO 排队本身也不能任意移到最后，否则与 Promise、CE 的相对顺序会改变。[S16][S22]

### 5.2 T84 的最小加强

保留 k459 的 added 顺序，增加两项约束即可明确现有缓存的责任：

- 每个父桶增加发布修订号，覆盖**内容和顺序**：added/removed、父链、prev/next 锚、同长重排、rekey、基底替换。长度相同不代表依赖相同。
- 缓存推进到某个操作前缀，必须证明所有条目已经完成处理。`link` 缺席应区分“已确认不再属于此父”和“信息尚未发布”；前者可按最终语义跳过，后者不能以成功处理记录水位。

成熟实现可用 `Ready / MovedElsewhere / Removed / NotPublished` 等内部状态；不要求每次都扫描桶。主要目标是发布纪律让公开读根本看不到 NotPublished，开发断言用于发现旁路。单独加一个全局 epoch 而仍让条目在不完整时入缓存，不足以防止同样的问题。

removed 路径不能机械前移。移动过程中必须保护新父链，旧父清理只有在它仍对应本次旧关系时才能生效；原邻居和 MO removedNodes 由记录保存，而不是依赖延迟删除旧链。k459 特意保留的 removed 顺序应先用 move/replace/fragment 用例证明可替换，再调整。[S03][S04]

### 5.3 读取屏障的职责

伪代码仅表达协议，不是可直接合入的补丁：

```text
公开读取(receiver, raw_arguments):
    ValidateReceiverAndSecurityPerIDL(receiver)
    args = ConvertArgumentsPerIDL(raw_arguments)   // 此处可能重入作者脚本
    context = resolveCurrentContext(receiver)     // 转换后重新确定文档/树范围
    required = context.published_seq
    view = ensureSemanticView(context, required)
    assert view 覆盖全部 required 操作，且 NodeKey/树范围相符
    result = readWithoutAuthorCallbacks(view, receiver, args)
    释放内部借用
    return wrapCanonicalNodes(result)
```

`ensureSemanticView` 的快路径只有版本检查。落后时只重放缺少的连续后缀。必须满足：

- 不 drain、clear 或推进 renderer 的日志确认；
- 不调用 `_moFlushObserversNow`、微任务 checkpoint 或宿主完整 apply/render；
- 不重做原变异的可观察副作用；
- 不在持有 Mutex/RefCell 借用时调用 JS、CE 或其他可重入逻辑；
- 旧缓存、基底不存在、完整空结果是不同状态，不能用 `value || fallback` 把合法空列表/空串折叠成陈旧宿主数据。

如果确实需要执行作者代码，先结束当前内部读取作用域，回来后重新取得视图。不能拿一个旧 token 跨 callback 继续遍历并同时声称结果来自最新状态。

### 5.4 分阶段实施边界

| 阶段 | 最小范围 | 完成判据 |
|---|---|---|
| P0：固定已修行为 | 保留 k459；补常驻 static-trigger / 清理循环 / 提前重读断言 | 当前目标页仍完整通过；不再次记 +77 |
| P1：发布顺序收口 | childList 关系登记、内部刷新与 T84 已处理前缀；审计 form hook、handle、part04 旁路 | 任一同步读取点不见半发布关系；k117d 另作归因 |
| P2：闭合导航族 | childNodes、children、parent、first/last、siblings 的同源视图；版本与基底前缀 | 同版本全部导航不变量成立，raw+overlay 不双算 |
| P3：查询与身份扩展 | NodeKey、detached 生命周期、id/name/qSA/form、属性与状态 | 查询/导航/表单同源；移除旧节点仍可读但不重新进入当前树 |
| P4：稳定语义树与渲染解耦 | 语义节点不随 render reparse 销毁；压缩日志与局部索引 | 语义视图正确，渲染可滞后但消费不丢失/不重复 |

阶段标签是本文实施建议，不是仓库既有里程碑。P2 只完成导航族时不能宣告“整个 DOM 已统一”；每阶段都保留前一阶段的行为回归，并单独测量其成本。

> 来源说明：本章为设计建议。k459 顺序、T84 水位、完整 flush 副作用与现有空值补偿教训均有源码依据；尚未实现或验证这些新约束。

## 6. MutationObserver、identity、live collection 与 GC

### 6.1 三种进度分别管理

**语义状态发布、MutationRecord 排队、MO 微任务通知是三件事。** DOM 写完后的下一条同步读应看到写入；记录可以同步由 takeRecords 取得；用户 callback 在规定的微任务通知阶段运行。读取次数不应增加记录或改变通知时机。[S13][S21]

设计验收例：同一 task 中 append(n) 再 remove(n)，callback 应可拿到历史记录，同时读取到最新父已经为空。记录中的 added/removed 成员固定，引用的 n 仍是同一个活节点对象；不能按某条 record.seq 把 callback 的 DOM 查询锁到旧版本。

移除子树后、通知前的 transient observation 另有生命周期。`takeRecords()` 只取走队列，不应误清该观察关系；读取屏障也不能借清 observer 队列来压缩语义日志。callback 内再变异须按每个 observer 的队列处理：当前 observer 的新记录留待后续通知，但本轮列表中尚未调用的另一 observer 可能在本轮取队列时收到它。不能设置“callback 内所有变异一律下一轮”的门禁，也不能因屏障重放再次伪造记录。[S13][W05][W06]

### 6.2 wrapper 与集合身份

live collection 是一个稳定对象加可更新的成员视图。`childNodes` 与 `children` 应各自保持适用的 SameObject 契约；它们不是同一个集合，成员类型也不同。qSA 的成员集合在调用时固定，且即使无变异，重复调用也必须返回不同的 NodeList 对象；允许共享内部成员缓存。旧列表引用的节点不会因此变成旧节点副本，成员 Node wrapper 仍须遵守身份约束。[S13][S14][S19][S20][W03]

建议集合持有 `(rootNodeKey, filter, dependency_stamp)`；第一次读取或依赖失效时更新成员，未失效时直接复用。namedItem/id/name 依赖独立于纯 children 成员依赖。不要为每次属性更新刷新所有容器的 childNodes，也不要清 identity 表来释放可重建的成员缓存。

容量压力下允许丢掉成员索引、解析选择器或计算缓存；只要页面仍持有 collection/wrapper，就不能把新读取换成另一个对象或让旧 collection 失去更新能力。超过当前 512 键阈值的场景应成为明确回归用例。[S04]

### 6.3 节点可脱离树但仍存活

节点移除只更改连接关系、树范围和查询成员资格。下列引用仍可能使其存活：页面变量、已保存的 qSA 结果、MO 记录、live collection 的根、Range/Selection 端点及事件系统引用。GC 须跟踪这些实际对象关系；不能用“已从宿主 snapshot 消失”判断可销毁。

推荐 canonical wrapper 映射使用与 GC 协作的弱映射/可追踪句柄；正在被 JS、记录或集合引用的节点照常强可达。桶、别名索引、旧 checkpoint 和历史日志须及时解除不再需要的引用。generation 防止 slot 复用后让旧 NodeKey 指向新节点。

GC 验收应在引擎测试中使用可控 GC 和存活计数，验证“有引用不失活、释放引用后可回收”。不要用网页中一次 WeakRef/FinalizationRegistry 的时间结果作为确定判据，也不要让导航关闭新文档时误清仍被旧引用持有的节点状态。

> 来源说明：MO/live 规则为规范与 WPT 要求；缓存/GC 组织方式和测试方法为作者设计；本次没有执行 GC、内存或泄漏测试。

## 7. Chrome、WPT 与引擎回归验收

以下全部是待执行方案。表内“应”是预期，不是本次测试结果。

### 7.1 先固定分母与证据链

本次读到的取样脚本并未使用同一个 WPT_REV：DOM 子集为 `92cf24df3e2ae47139c3c9b94fc05fb6ba369225`，HTML 基础与 observers 子集为 `315976933870b34d6ea30e3f6643403edae678ba`。账本的整体对齐版本不能替代具体文件来源。验收应登记每条用例的实际源版本、资源哈希及运行计划；本研究另核对的上游 WPT `59538cb103a2bfbd676a27ef806cc7ee7706107e` 只作为补充用例来源，不能直接混入既有分母。[S28][S29][S30]

继续使用现有 source→binary→plan→result 绑定门禁，不另造一套宽松统计：

- 固定源码真实字节、构建选项、binary_id、corpus_id、case/subtest keys、执行参数与预算；候选和基线使用独立构建目录与不可变二进制。
- 预期 case/subtest 集合来自独立计划，不能根据候选输出反推；缺页、少注册、重复结果、截断、超时、信号退出单列。
- 逐 `(case, subtest)` 计算 F2P、P2F、GONE、NEWSUB 与不变项。77 项是已入账修复，不再次计算为新收益。
- 现有门禁的 BOUND 只证明归属，`acceptance=NOT_ASSESSED` 不等于验收通过。完整性为 false 的腿不能成为全量通过证据。
- syntax/semantics/DOM 按同一预算成对复验；保留所有原始输出，不能只发布最高通过率的一轮。[S26][S27]

Chrome 使用执行时实际可用的固定版本，记录完整版本号、flags、headless/窗口模式、操作系统及测试服务器资源版本。让 Chrome 和 ZeroWeb 运行同一 fixture、同一测试断言与操作序列；比较身份关系、节点次序、属性、异常和事件 trace，不比较两个进程内部的 NodeKey。Chrome 的结果是差分证据；与规范或 WPT 冲突时保留冲突并进一步判断，不能无条件以 Chrome 某次行为改写规范。

### 7.2 最小目标回归与统一读面矩阵

| 编号 | 触发序列 | 关键断言 | 层级 |
|---|---|---|---|
| A01 | parser 创建的父节点下同步插入两个 form；提前取得并读取 live collection | childNodes 与 children 来自同一树；所有直接 Element 次序相同，节点 `===` | Chrome＋引擎＋目标页 |
| A02 | 用 while(firstChild) 清理并重建同 ID form，连续多轮 | 每轮真的清空；无旧 form 累积；控件 owner 指向本轮预期节点 | 目标 form_attribute 页 |
| A03 | Text、Comment、Element 混合追加/删除 | children 是 childNodes 的 Element 过滤；不能要求两者长度普遍相等 | DOM WPT＋引擎 |
| A04 | 同父移位、跨父移动、replaceChild/replaceWith、fragment 批插入 | 关系双向一致、次序正确、无重复成员；旧父清理不删新父链 | DOM WPT＋引擎 |
| A05 | 先持有 childNodes/children，再增删、innerHTML 清空、移除父本身；包含 `_zwMEl` 和 iframe factory 两域 | 持有的 live 对象更新；适用的 SameObject 不变；detached 后仍可读 | DOM WPT＋引擎 |
| A06 | 创建超过 512 个集合根；持有早期对象后再修改 | 缓存容量处理不换对象，不让早期集合停止更新 | 引擎＋Chrome 行为对照 |
| A07 | 同条件 qSA 两次；保存旧列表后移除/移动成员 | 两个 NodeList 不同；旧列表成员固定；成员节点状态/身份仍当前 | DOM WPT＋引擎 |
| A08 | 对同一节点由 create/append返回值、childNodes、children、qSA、getElementById 取得 | 可比较域内引用一致；expando/listener 保留；改 id 后旧 id 不再解析到它 | 引擎＋Chrome |
| A09 | 两文档 adopt/insert；节点创建后尚未暴露即采用的变体 | ownerDocument、两边查询同步变化；原对象与 creation realm/prototype 保留 | adoption WPT＋引擎 |
| A10 | 重复 id、改 form/id、插入/移除较早同 ID 节点 | 当前树序决定 owner；首个同 ID 是非 form 时不能跳过它找后面的 form | HTML WPT＋Chrome |
| A11 | disconnected、ShadowRoot、DocumentFragment、template.content 中同 ID | 各 API 遵守各自树范围；不得补查全局 document 造成跨树关联 | HTML/DOM WPT＋引擎 |
| A12 | 保持同一个空 Text；data 从空改为 x 再改为空 | childNodes 成员不变，`:empty` 从 true→false→true；字符数据依赖失效 | CSS＋引擎 |
| A13 | 参数对象的 toString 中移动/adopt 节点或改 ID；另用非法 receiver | 转换后读取新状态；非法 receiver 按 IDL 先拒绝，不多执行转换副作用 | 引擎＋Chrome |
| A14 | 同 task 多次写读、takeRecords、Promise 与 CE 交织 | 每次同步读一致；记录不因读取增减；回调时机与 trace 正确 | MO/CE WPT＋引擎 |
| A15 | 导航/新 realm、同线程双 WebView、旧节点仍被引用 | 文档版本隔离；新文档不复用旧身份；仍可达旧节点不被误销毁 | 引擎生命周期测试 |
| A16 | dialog remove→reinsert→close | open、hasAttribute、matches 与当前查询成员资格一致；保留最新局部修复 | HTML WPT＋引擎 |
| A17 | document.open 前保留旧 body、文档和 realm 引用，再 write/close | 旧 body 断连且仍可读，新 body 查询一致；内容重置不自行替换文档/realm 身份 | DOM WPT＋引擎 |

A12 还覆盖独立语义风险：当前 Rust `:empty` 实现把任意 Text 节点计为非空，文本 setter 又没有推进 content_rev。因此需分别断言“选择器语义正确”和“文本修改后的依赖更新正确”，不能把二者合并归因成同一个缓存问题。使用非空字符 x，避免空白文本规则版本差异。[S10][S18]

A10 的规范要点是先找同树第一个 ID 匹配元素，再判断它是否为 form，且保留解析器关联的特定规则。不要把 form owner 简化成永远向上找祖先 form，也不要借统一查询删掉 parser 特例。[S15][S23][W10][W11][W12]

### 7.3 建议补充的常驻行为用例

下面是测试设计示意，尚未执行；正式接入时复用已有 testharness 和 fixture 清理设施。原路径回归必须有一组在初始 HTML 源码中声明普通空 div 父和静态 form 属性触发器，并通过 createElement/appendChild 插入 runtime handle；不能只用动态 innerHTML 建立触发器。fixture 不处于 form 祖先内。初始 HTML 示意为：

```html
<div id="read-view-host"></div>
<input id="read-view-static-trigger" form="read-view-form">
```

同步脚本中，fixture 指向上述 div，staticTrigger 指向上述 input：

```js
const heldNodes = fixture.childNodes;
const heldElements = fixture.children;
for (let round = 0; round < 3; round++) {
  while (fixture.firstChild) fixture.removeChild(fixture.firstChild);
  assert_equals(heldNodes.length, 0);
  const first = document.createElement('form');
  first.id = 'read-view-form';
  const second = document.createElement('form');
  second.id = 'read-view-form-other';
  fixture.appendChild(first);
  fixture.appendChild(second);
  assert_equals(fixture.childNodes, heldNodes);
  assert_equals(fixture.children, heldElements);
  assert_array_equals(Array.from(heldNodes).filter(n => n.nodeType === 1),
                      Array.from(heldElements));
  assert_equals(heldNodes.length, 2);
  assert_equals(fixture.firstChild, heldNodes[0]);
  assert_equals(heldNodes[1].parentNode, fixture);
  assert_equals(heldNodes[0], first);
  assert_equals(heldNodes[1], second);
  assert_equals(staticTrigger.form, first);
}
```

该例不替代完整 `form_attribute.html`。fixture 要接在有效文档树中，并保证外部不存在相同 ID 的 form；另设重复 ID 用例，避免把测试隔离问题误判成引擎错误。增加 insertAdjacentHTML 插入 form/input、JS 创建父、Text/Comment 混入等变体，但保留初始静态触发＋handle 插入这一组。最有区分力的版本是在结构修改触发内部集合/form-owner 重读的路径中检查上述不变量，而非只在任务末尾读取最终树。

该示例同时包含 P0/P1 的已修行为保持与 P2 的集合身份契约。首次执行先记录当前基线：例如 plain/iframe 的 Array 分支可能已不满足 SameObject/live 断言，应列为待实现契约；不能把它记成本次发布顺序修复引入的 P2F。已修目标与新增契约分组统计，保留实际失败。

### 7.4 MO 与 CE 的时序验收

至少覆盖：同步 takeRecords、普通 callback、disconnect、removed subtree 的 transient observation、callback 再变异、多 observer 相互作用、CE connected/disconnected/adopted/formAssociated callback 内重读与再变异。[S21][W04][W05][W06][S22]

可使用一个顺序明确的场景。前置条件是 p 已连接到 document；x 在 define 后创建、已升级且初始无子节点；observer 在 setup 完成后注册，record queue 为空；observer callback 只记录 trace，不再变异或排微任务。先排 `promise-before`；向 p 追加 x；x 的 connectedCallback 记录 ce，验证当前父链，再向自身追加 span 并排 `promise-ce`；外层 append 返回后记录 returned 并排 `promise-after`。在这个特定配置下，拟验收 trace 为：

`ce → returned → promise-before → mo → promise-ce → promise-after`

observer 观察 p 的 childList+subtree，预期拿到 p 追加 x 与 x 追加 span 两条记录，读取到最终关系。此处是根据排队位置推导的待验证预期，不是 Chrome 实测。用下一个 task 收集完整 trace；不要通过 getter 触发 flush 让 trace“凑齐”。再增加 callback 内移动/删除 x 的变体，以一次性标记限制动作，避免重连后递归移动，并确认外层不恢复旧关系。多 observer 版本须依据逐 observer 取队列规则另写预期，不能套用单 observer trace。[S13][S16][S22]

### 7.5 可直接复用的上游 WPT

本次已阅读的补充上游样例按固定提交链接列出；接入前先检查当前锁定语料是否已有等价用例。补充样例单独统计，不能无说明改变主分母。

| 用例组 | 参考源文件 | 能约束的行为 |
|---|---|---|
| live 集合 | [Node-childNodes][S19]、[ParentNode-children][S20]、[NodeList-live-mutations][W01] | 对象身份、持有集合、索引/item 与成员变化 |
| childNodes 缓存 | [Node-childNodes-cache][W02]、[cache-2][W07] | 各插入/替换路径缓存失效 |
| 查询新鲜度 | [ParentNode-querySelectorAll-removed-elements][W03] | 新查询不返回已移除节点；旧列表 static/NewObject 由 A07 另验 |
| MutationObserver | [takeRecords][S21]、[disconnect][W04]、[transient observers][W05]、[callback order][W06] | 记录、暂态观察与交付顺序 |
| 同步重入与身份 | [appendChild CE versus script][S22]、[realm preserved across adoption][W09] | CE/脚本重入、跨文档身份 |
| form owner | [form_attribute][S23]、[form-attribute-tree-mutations][W10]、[form-removal][W11]、[form_owner_and_table][W12] | 动态关联、树序、移除、parser 特例 |
| 文本依赖 | [empty-pseudo-child-changes][W13]、[empty-pseudo-in-has][W14] | 文本与选择器依赖传播 |

### 7.6 只适合引擎层的版本与恢复测试

这些测试检验公共语义和恢复能力，不要求锁死内部类名或函数调用顺序：

1. **基底前缀：** 同一操作先进入宿主基底，随后查询；节点只出现一次。基底＋其序号成对替换，不允许混搭。
2. **等长代际：** drain 后重新追加同数量日志；同父 same-length reorder；document/view 重建；确保旧 key 不误命中。
3. **重放失败：** 中间操作故意拒绝，验证没有“新版空结果”；部分改写投影失效，恢复后每条效果只出现一次。
4. **覆盖缺口：** 未支持的操作不能被视为成功前缀；预算触顶不返回旧 DOM 冒充当前结果。
5. **副作用隔离：** 一次真实变异后重复读，MO 记录、CE 计数、脚本执行、网络请求与渲染次数不因重放增加。
6. **生命周期：** 可控 GC 下保留 wrapper/collection/record/Range 引用仍可用；释放引用后结构可回收；slot 复用不指向错误节点。
7. **双文档：** adopt 的每个允许重入点，两边查询、ownerDocument、索引互相一致；多个 WebView 不相互清缓存。

对 P0/P1，先跑目标页、上述最小回归及相邻既有引擎测试；P2/P3 扩展到 DOM 导航、选择器、集合、HTML forms、MO 与 CE；P4 再覆盖 parser、script、样式/布局与导航生命周期。已有两个 k117d 红项保留名称、首次失败断言和实际值，作为独立待修项；不能为使新门禁“全绿”删除它们或改预期。

> 来源说明：文件与已有门禁来自源码；Chrome 流程、A01–A17、时序场景和引擎测试均为验收设计。本章没有新测得的通过数量或耗时。

## 8. 性能目标与测量方式

正确性门禁应先通过，再比较成本；不得以服务 stale 状态换取漂亮的 getter 时间。

### 8.1 先验证工作量，再看墙钟

| 负载 | 设计目标 | 建议计数 |
|---|---|---|
| 一次写后重复 R 次只读 | 至多补齐一次，其后无重复历史重放 | barrier 快/慢路径、replay_ops、clone/DOM 重解析次数 |
| M 次简单局部变异，每次马上读 | 每个投影只消费新增后缀；避免累计前缀重扫 | 按序号统计消费次数与检查次数；区分重建原因 |
| 大子列表、按索引或 length 读取 | 无变异时复用成员视图；不为每个 length 复制整个数组 | 返回结果复制量、遍历节点数、分配字节 |
| 许多无关子树/集合/文档 | 无关变异不重建已持有对象；局部缓存只按依赖失效 | invalidated/rebuilt collection 数、wrapper 新建数 |
| 长期写入＋日志压缩 | 历史和 detached 引用可按生命周期回收 | journal 字节、存活 NodeKey/wrapper、峰值与稳态内存 |
| 大 fragment/innerHTML/adopt | 成本随必要节点/载荷/索引变化，避免再解析同一内容 | 解析次数、处理 K、受影响索引量 |

无 pending 的读取屏障可以是 O(1)，不表示整个 childNodes/getter/qSA 为 O(1)。最新 plain/iframe first/last/count 还会经 children 扫描并分配数组，需单独统计这一成本。[S36] 当前 T84 即使缓存命中也会 `res.slice()`，返回 K 项就至少支付相应复制成本；querySelectorAll 的搜索与输出也有自身成本。局部 revision 只能避免不必要的失效，不能自动消除 `_zwHCLiveInvalidate` 现有的集合全扫。[S04]

简单增量在同一投影内“每条只应用一次”应成为确定性计数门禁。检查次数也需统计，防止效果只应用一次却每次仍从历史开头遍历。合法完整重建应有原因标签和单独成本，不能隐藏在普通 cache hit 指标里。

### 8.2 性能对照矩阵

建议独立运行以下规模梯度，而不把所有变体塞进一个长脚本：

- 读多写少：同父 1/100/10000 个节点，固定写一次后重复读；分别测 length、item、迭代与 qSA。
- 交替写读：小父节点不断 append/remove/move，历史长度增长；比较每千次操作成本是否随历史变大。
- 关系压力：同数量集合分布在一个根和多个无关根，比较局部与全局失效工作量。
- 身份压力：超过 512 个集合根、重复 id、频繁改名、跨文档移动；同时验证行为正确。
- 大操作：一次 fragment/innerHTML 替换，区分写入、首次读、重复读和之后渲染的成本。
- 无读批写：检查惰性物化确实没有强制每次完整重放，同时写时同步语义与副作用仍正确。

上述数量是建议测试规模，不是已测容量或性能结果。选择规模时还应遵守仓库的内存与运行预算。

A/B 固定源码与二进制、同 flags、同语料、同机器和预算；预热与测量分开，在可比负载窗口交替运行 A/B/B/A，保留所有轮次。报告总耗时、首次读和稳定读的分布、峰值内存及计数；小差异若落在波动内标为未证实。不要用 Chrome 与 ZeroWeb 的单次时间比代替同引擎前后对照。

不预先虚构百分比收益门槛。第一轮先测出稳定基线与噪声，之后才确定项目可接受的时间/内存预算；可以立即约束的是：无写读不重复 replay、无重建读不重新解析 DOM、纯语义读取屏障不额外触发渲染/布局刷新或交付 MO，以及目标/邻域无新增语义回归。新选择器的首次解析/编译是另一个成本，不能被 DOM 重解析门禁误判；样式/几何读取所需的合法刷新也应单独分类。

> 来源说明：slice 和全扫为源码事实；成本模型、计数与 A/B 方法为设计建议，没有性能实测。

## 9. 可实施结论与证据边界

**下一份最小修复应针对发布协议和已消费水位，不重复 k459，也不先重写整个 DOM。** 保留已有 +77；补常驻行为用例；收口 form hook、held collection 刷新等早读路径；让 T84 对未发布依赖拒绝推进成功水位。随后再以导航族为第一个闭合读面引入带版本的 CurrentReadView，逐步扩展到查询、form owner 和稳定节点存储。

| 结论 | 证据强度 | 尚需什么 |
|---|---|---|
| k459 已处理原 77F | 实际代码 diff＋最新账本；结果未本地复跑 | 后续修改保留目标页回归 |
| raw/query/JS overlay 仍分层 | Rust callbacks 与 JS 双边源码 | 实施完整覆盖契约 |
| 完整宿主 flush 不适合 getter | webview/pipeline 可见副作用 | 抽出纯语义物化入口 |
| 若干提前重读/身份/文本依赖仍有风险 | 静态路径和规范对照 | 最小反例运行，首次失败断言 |
| k117d 根因与本方案收益 | 尚未确定 | 对当前两项红测试单独定位 |
| 统一视图能减少分歧入口 | 架构推论 | 分阶段实施与行为回归 |
| 增量/局部版本的实际速度与内存收益 | 未测 | 固定二进制 A/B 与工作量计数 |

本次完成了固定源码、提交、账本、相关历史教训及上游规范/WPT 的交叉阅读，并在落库前核对后续 6 个提交及整合阶段的 Range 文档/对话框标注更名两项更新。此次交付仅更新研究文档、相关 RFC 和导航入口；没有运行时修复，没有运行构建/行为测试，也未取得原诊断临时产物。实施与验收仍按本文阶段另行推进。

## 参考来源

主要源码链接固定到初次研究基线，§1.4 的增量链接固定到落库复核基线；提交链接区分“实际代码修复”和“账本收账”。WPT 补充源固定到本次阅读的上游提交，未声称等于 ZeroWeb 当前语料版本。规范链接为 2026-12-20 读取的 Living Standard。

### 主要证据入口

| 类型 | 来源 |
|---|---|
| 历史问题与已修状态 | [k458 诊断][S01]、[k459 代码修复][S24]、[k459 收账][S25]、[固定 main HTML 账本][S02] |
| JS 可见性与集合 | [part01][S03]、[part03][S12]、[part04][S08]、[part05][S04] |
| Rust 读面与宿主应用 | [callbacks][S05]、[DOM bridge][S11]、[webview][S06]、[pipeline][S07]、[Document][S10] |
| 标准与外部实现 | [DOM][S13]、[Web IDL][S14]、[HTML forms][S15]、[CE reactions][S16]、[CSS Selectors][S18]、[Blink 固定源码][S17] |
| 验收基础 | [质量门禁][S26]、[绑定门禁][S27]、[k117d 测试][S09]；上游用例见 §7.5 |


[S01]: https://github.com/leizongmin/ZeroWeb/commit/8bdd58aeb72ef59b0fdeeb1642f8df81052f30c6
[S02]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/goal/wptfyi-html/master.md
[S03]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part01.js
[S04]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part05.js
[S05]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_bridge/callbacks.rs
[S06]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/webview/src/webview.rs
[S07]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/pipeline/mod.rs
[S08]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part04.js
[S09]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_bridge_tests/part204_k117b_element_internals_pins.rs
[S10]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/dom/src/document/mod.rs
[S11]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_bridge.rs
[S12]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part03.js
[S13]: https://dom.spec.whatwg.org/
[S14]: https://webidl.spec.whatwg.org/#dfn-create-operation-function
[S15]: https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#association-of-controls-and-forms
[S16]: https://html.spec.whatwg.org/multipage/custom-elements.html#cereactions
[S17]: https://chromium.googlesource.com/chromium/src/+/4b6d17a284ef757358f7c935ec3506771031f5ef/third_party/blink/renderer/core/dom/container_node.cc
[S18]: https://drafts.csswg.org/selectors/#the-empty-pseudo
[S19]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/Node-childNodes.html
[S20]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/ParentNode-children.html
[S21]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/MutationObserver-takeRecords.html
[S22]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/Node-appendChild-cereactions-vs-script.window.js
[S23]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/html/semantics/forms/form-control-infrastructure/form_attribute.html
[S24]: https://github.com/leizongmin/ZeroWeb/commit/ad865fa17a133da3fecfc7caa25b438a326187d2
[S25]: https://github.com/leizongmin/ZeroWeb/commit/fc919d8f67e63ea8d91a927ff3a8f5d6cb481d65
[S26]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/engineering/quality-gates.md
[S27]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/engineering/wpt-binding-gate.md
[S28]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/tests/wpt-runner/scripts/fetch-dom-subset.sh
[S29]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/tests/wpt-runner/scripts/fetch-html-testharness-subset.sh
[S30]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/tests/wpt-runner/scripts/fetch-observers-subset.sh
[S31]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-11/2026-11-14-selhandle-registry-sync-split-faces.md
[S32]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-10/2026-10-14-js-dom-wrapper-family-identity.md
[S34]: https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-10/2026-10-27-thread-local-cache-guarded-by-process-global-generation.md
[W01]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/NodeList-live-mutations.window.js
[W02]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/Node-childNodes-cache.html
[W03]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/ParentNode-querySelectorAll-removed-elements.html
[W04]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/MutationObserver-disconnect.html
[W05]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/MutationObserver-transient-registered-observers.window.js
[W06]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/MutationObserver-callback-order.window.js
[W07]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/Node-childNodes-cache-2.html
[W09]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/dom/nodes/node-realm-preserved-across-adoption.html
[W10]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/html/semantics/forms/form-control-infrastructure/form-attribute-tree-mutations.html
[W11]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/html/semantics/forms/form-control-infrastructure/form-removal-resets-form-owner.html
[W12]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/html/semantics/forms/form-control-infrastructure/form_owner_and_table.html
[W13]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/css/selectors/invalidation/empty-pseudo-child-changes.html
[W14]: https://github.com/web-platform-tests/wpt/blob/59538cb103a2bfbd676a27ef806cc7ee7706107e/css/selectors/invalidation/empty-pseudo-in-has.html


[S35]: https://github.com/leizongmin/ZeroWeb/compare/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a...6da4ed74abe5b29ad8fd6672d895d694c4d71357
[S36]: https://github.com/leizongmin/ZeroWeb/commit/c24fa2001da84ae58363ff6a7e494fefdea60284
[S37]: https://github.com/leizongmin/ZeroWeb/commit/3d77320dba20a54cba946691842fc936f6b4a379
[S38]: https://github.com/leizongmin/ZeroWeb/commit/d1664e06da7e8f0671c2ce71554c5129f66897da
[S39]: https://github.com/leizongmin/ZeroWeb/blob/6da4ed74abe5b29ad8fd6672d895d694c4d71357/docs/goal/wptfyi-html/master.md
[S40]: https://github.com/leizongmin/ZeroWeb/blob/6da4ed74abe5b29ad8fd6672d895d694c4d71357/docs/goal/wptfyi-dom/master.md

[S41]: https://github.com/leizongmin/ZeroWeb/commit/d60b702d110e67882c7281cfdd16a39407e946e4
