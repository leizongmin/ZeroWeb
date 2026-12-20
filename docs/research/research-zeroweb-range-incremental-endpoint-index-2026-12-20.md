# ZeroWeb Range：用节点端点桶与稀疏祖先索引消除无关扫描

日期：2026-12-20（Asia/Shanghai）

状态：架构预研与验收设计；未实施、未运行 ZeroWeb/WPT/性能/GC 实验。

历史基线：k445 `bce482fd40aff93108266067bc863b9c600853aa`。

本次源码快照：`bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a`，远端 main 在本次读取时指向该提交。

范围：Range 端点候选定位、DOM 变异、Selection、GC、回归验收。保留 k445 既有缓存；MO 队列、`_zwTextEls`、R140 live NodeList 等 v9 待归因项不纳入本次实现建议。预研阶段只读；本次仅同步方案与导航文档，未修改引擎、测试或构建配置。

## 入库复核与执行交接（2026-12-20）

入库前核对 main `6da4ed74abe5b29ad8fd6672d895d694c4d71357`，相对研究快照新增 6 个提交。`part03.js` 的键缓存及三条 adjust 区块保持文本恒等；`part06.js` 整文件及原 k445 技术总结未变，注册表全扫这一研究前提仍成立。文内原有源码链接和行号继续固定在 `bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a`，避免将新行号与旧证据混用。[S29]

新增 k463 的显式/隐式 document.open 路径经 `removeChild(oldBody)` 与 `appendChild(newBody)` 替换 body；后续实施须将 document.open/write/close 纳入变异来源审计，验证旧 body、后代 Range、Selection 和祖先摘要的维护。这是补充的待验收入口，尚未发现或复现该路径的 Range 回归。[S30]

并行实现从第 3 章的身份/唯一状态及第 9 章阶段 0–1 开始；阶段 2 接入删除子树索引，阶段 3 仅在大桶仍构成瓶颈且完整读写成本有收益时启用。验收使用第 7–8 章，不把本次文档入库记成实现进度或新增通过数。当前状态：方案已完成，索引实现、WPT、性能与 GC 验收均未运行。v9 保持原任务边界。

## 阅读与证据口径

| 标记 | 本文用途 | 如何解读 |
|---|---|---|
| 一手事实 | 固定源码、规范、上游测试生成器 | 已阅读；源码比对不等于运行验证 |
| 仓库记录 | k445 提交、技术总结、控制面记账 | 是原作者记录的测量，本次未复跑，未取得其本地完整原始日志 |
| 推导 | 复杂度、反例、静态用例数 | 给出前提，不作为新性能实测 |
| 方案 | 数据结构、维护协议、实施顺序 | 本文设计，尚未实现 |
| 拟验收 | 门禁、数据集、阈值 | 将来需要执行；本文没有 PASS 结果 |

## 执行摘要

**建议分三层推进：稳定节点身份与统一端点写入口，节点反向索引与稀疏祖先索引，热点容器内的有序 offset 树。容器迁移立即完成，offset 批量变换可以惰性实现。**

1. `node → endpoints` 能让 CharacterData 和插入操作跳过其他节点的 Range，但它不是完整答案。反复删除测试子树会把旧端点迁到共同父节点，平铺父节点桶仍可能退化为全扫。
2. 删除子树需要查找“容器位于该子树内的端点”。推荐维护子树端点计数和仅包含非空分支的子索引，而不是给每个祖先复制完整端点集合。
3. 对大桶再增加按 offset 非降序排列的平衡树：插入和删除是后缀加减，replaceData 是区间收缩加后缀平移。lazy tag 应保持逻辑值、排序查询与读取始终一致。
4. `RangeState` 应成为唯一端点事实源。当前公开字段、`_startOffsetBase/_endOffsetBase`、`_mode` 以及 Selection 保存槽存在多条更新路径；只修改 R260/R262/R263 会漏掉 splitText、构造、clone 与编辑补偿。
5. 索引不能强持有 Range，也不能依赖 GC 在长同步循环中发生。新路径必须覆盖超过 8192 个仍被页面持有的 Range；现有注册表的按年龄丢弃行为不能成为新契约。
6. 算法门与整页门分别验收：前者证明没有把扫描转移到 setter、祖先维护和清理，后者证明同一 270 秒预算下实际完成更多用例，最终完整完成固定清单。本文不承诺具体提速比例。

实施循环：先固定源代码与语料身份，建立独立参考状态；逐阶段开启索引，检查每个变异后的端点和维护成本；最后关闭诊断模式，用冻结二进制完成配对 WPT 验收。

## 1. 基线核对：哪些数字可以用于本方案

### 1.1 k445 与当前源码

本次分别读取 k445 与固定 main 的 `part03.js`，提取 `_zwKeysOfCached`、`_zwAdjustRangesForData`、`_zwAdjustRangesForRemove`、`_zwAdjustRangesForInsert` 的代码区块作文本恒等比较，四块均相同。当前三个 adjust 仍访问 `globalThis.__zwLiveRanges` 并遍历注册表；Remove/Insert 还存在预筛与正式处理两轮路径。[S1][S3]

因此本次研究的算法前提在该 main 快照仍成立。此前缓存减少的是逐条目的 trap 读与祖先链读取成本，没有建立按变异目标直接取得端点的结构。[S1][S2][S3]

| 项目 | 已核对记录 | 本文使用方式 |
|---|---|---|
| 单页预算 | ×3，约 270 秒 | 后续主验收保持同预算、同 runner 参数 |
| dataChange solo | 提交记录 1471→1823；总结用约 1500→1823 描述 | 历史单页结果；1500 是概括值，不能与 1471 混算百分比 |
| dataChange 双臂电池 | 1617→1814；两臂页级 Timeout 都仍为 1 | 与 solo 分开记账；1814 不能代替 1823 |
| replaceData 双臂电池 | A=B=1146 | 必须纳入后续回归；不能把 dataChange 收益外推到它 |
| setup 探针 | `@reg601` 的 setup-full 44.6→25.2 ms | 仅描述原探针窗口，不能当整页各阶段占比 |
| v9 残差 | 技术总结登记约 90 ms/子测尚未归因 | 本次不重复探针，不把这些成本算作端点索引的确定收益 |

以上数值来自同一仓库的多份记录，并非独立复现实验。[S1][S2][S6]

### 1.2 “2808”与超时截断的分母

DOM 导入脚本固定 `WPT_REV=92cf24df3e2ae47139c3c9b94fc05fb6ba369225`。该版本 `Range-mutations.js` 的 dataChange 生成器包含 13 种 CharacterData 节点、6 种 Range 形态、3 个属性、6 种赋值组合，并各跑 selected/unselected 两种模式，静态推导为 `13×6×3×6×2=2808` 项。[S7][S8]

这是**上游生成器数量**，不是本次实跑枚举结果。正式验收仍需核对实际 runner 的资源闭包、过滤器、variant 与完整用例键清单。1823/2808 不能当作稳定兼容率；未执行到的后缀也不能记成真实失败。

尤其要注意：上游 selected 分支在 `getSelection().rangeCount===0` 时直接返回，可能没有执行后续变异断言。固定 WPT 保持原样，另加会明确断言 Selection 已建立的定向用例，才能证明索引覆盖了该路径。[S8]

### 1.3 结论的证据验证

| 关键结论 | 交叉证据 | 置信度与处理 |
|---|---|---|
| 当前仍是注册表全扫 | k445/current 三函数恒等；循环源码；技术总结 | 高，源码事实 |
| 纯节点桶仍可能退化 | DOM pre-remove 规则；WPT `setupRangeTests()` 删除旧 testDiv 并重建 | 高可信推导，运行时聚集程度待测 |
| 身份与写入口是前提 | raw/masked 包装；多处分裂文本写点；历史槽脱钩记录 | 高，跨模块印证 |
| GC 不能作为同步扫描止血条件 | WeakRef 登记源码；ECMAScript kept-alive 与清理规则 | 高，规范与源码印证 |
| Selection 需保留对象与方向 | Selection 规范；独立保存槽与 removal hook | 高，规范与源码印证 |
| 270 秒内全页完成可否达成 | 当前仅有历史缓存结果，其他热路未归因 | 未知，不给提速承诺 |

> **来源说明（第 1 章）**：源码与上游生成器为一手事实 [S1][S3][S7][S8]；性能数为仓库记录 [S1][S2][S6]；父节点聚集与收益边界为推导。未新增运行结果。

## 2. 方案取舍：节点、祖先与 offset 分别解决什么问题

以下均为方案分析。定义：`R` 为已登记 Range 数，`E=2R` 为端点数；`B(v)` 为节点 v 的端点桶；`h` 为实际 DOM 深度；`K` 为本次必须迁移容器的端点数；`P(S)` 为被删除子树 S 内索引所覆盖的节点数。计数中包括尚未清理的弱引用占位，不能假定它们已经被 GC 删除。

| 方案 | 可以消除的工作 | 成本与反例 | 结论 |
|---|---|---|---|
| 节点反向桶 `B(v)` | Data/Insert 不再扫描所有 Range | 单桶仍为 O(桶大小)；Remove 若遍历全部 DOM 子树仍受子树规模影响 | 第一层必需 |
| 完整祖先倒排 `ancestor→所有后代端点` | 删除时直接取得相关端点 | 每端点维护 h 份 membership，空间 O(Eh)；创建、setter、GC 清理也付维护费 | 可作小原型参考，不推荐默认 |
| 稀疏祖先索引：计数＋非空子分支 | 删除时只下探含端点的分支 | 显式 setter 需维护旧新路径；弱引用残留会让计数保守高估 | 推荐的删除定位层 |
| 静态 DFS/Euler 区间 | 静态树内后代判断便宜 | 插入、移动、adopt 需重编号或复杂动态树；静态编号不能直接当增量索引 | 暂不采用 |
| 动态 Euler/order-maintenance 树 | 可统一支持动态子树范围查询 | 需要另一个完整动态树系统，接线与生命周期成本较高 | 当前无证据支持优先引入 |
| 每节点变异日志，读取时重放 | 写侧可 O(1) 追加 | 每次读取可能 O(日志长度)；未读端点阻止截断，压实可形成大桶暂停 | 备选，非首选 |
| 节点内有序 offset 树＋lazy tag | 避免扫描同父节点未受影响端点；批量平移/收缩 | 点读/重新定位增加树操作；排序、等值点、叶句柄与通知必须完整 | 热点桶的第二阶段 |

### 2.1 为何需要两级定位

固定 WPT 的 setup 会移除旧 `#test`，再在 body 开头插入新测试树。按 pre-remove 规则，旧树中的端点会迁到 `(body, oldIndex)`。若 oldIndex 为 0，接下来在 0 处插入只调整 `offset>0`，这批历史端点无需任何更新。[S8][S9][S12]

**推导：** 平铺 `B(body)` 仍会逐一检查它们；带逻辑 `maxOffset` 的桶可立即判空，有序 offset 树可只处理阈值右侧。这里的改进来自“避开不相关端点”，即使所有旧 Range 都仍存活也成立。

### 2.2 祖先索引应保存聚合信息

建议每个被端点路径覆盖的节点记录：直接端点数、子树端点总数、普通 DOM 父键，以及只含“子树计数非零”的子节点键集合。每个端点仅保留直接桶成员关系，避免在每个祖先存一份 EndpointId。

空间为 `O(E+P)`，P 是登记端点到普通 DOM 根的路径并集所占的索引节点数。没有过期元数据时，P 不超过对应 DOM 森林的节点数；清理延迟时还要计算弱死端点及其旧路径留下的记录，不能用当前活 DOM 节点数直接承诺峰值内存。极深且分散时 P 仍可能接近 Eh，不能宣称深度影响消失。与完整倒排相比，收益是共享祖先只保存一次聚合状态。

**只有 subtreeCount、不维护非空子分支集合还不够。** 在十万兄弟节点中仅一个分支有端点时，读取所有 childNodes 再筛计数仍需扫描十万项。删除查询应沿索引中的 activeChildren 下探；拓扑事实仍由 DOM 变异流程维护，不能靠旧 selector 路径猜测。

### 2.3 外部实现用于约束判断

本次读取的 Blink `Document` 仍在移除节点、插入/删除文本、splitText 等路径遍历 `ranges_`。固定 Servo 源码也有 document-level 弱 Range 登记与 owner-document 迁移。[S17][S18]

因此本文的方案是针对 ZeroWeb 的代理属性访问、多包装身份与长同步测试负载提出的工程选择。复杂度分析不能证明其实际性能胜过主流浏览器，也不能替代对新增索引维护成本的测量。

> **来源说明（第 2 章）**：测试树重建与规范变换为一手事实 [S8][S9][S12]；浏览器实现观察来自 [S17][S18]；数据结构、复杂度与推荐顺序均为作者方案，未测量。

## 3. 前置契约：节点身份、端点事实源与弱成员

### 3.1 节点匹配与公开 wrapper 分开

ZeroWeb 同一逻辑节点可能由 plain 对象、handle wrapper、selector proxy、masked/raw 对象、文本视图包装表示。工程指南明确要求匹配可归一，写回保留适当的原 wrapper；文本的 childIndex 又会被兄弟变化改写。[S3][S4][S11][S22][S28]

建议建立内部 `NodeKey`，与公开 Node 对象分离：

| 身份域 | 建议取得方式 | 必须保持的条件 |
|---|---|---|
| plain 工厂节点 | raw 归一后的 WeakMap 分配 token | raw/masked 两形共享 token |
| 宿主有稳定 NodeId/handle | runtime 身份域＋节点分配 ID＋allocation generation | 不因读包装器、换快照、移动而改变；复用 ID 要换 generation |
| 同底层节点的多个包装 | 包装 WeakMap 指向同一 logical token | 某个 wrapper 被回收不等于逻辑节点死亡 |
| selector 文本/尚无稳定句柄 | 物化时获得稳定节点 token；地址只用于解析 | 不能把 selector 或 `(parent,index)` 固化为永久身份 |
| 身份未解析的对象 | 进入显式兼容登记集合 | 索引查不到不等于不存在端点 |

`ownerDocument` 和普通树 root 是**可变归属**，不应直接作为永久 NodeKey 字段。adopt 后节点身份延续；若宿主跨文档搬迁改变 arena 地址，需要显式转发表延续逻辑 token。导航/新建 document 的新节点不能因 selector 相同继承旧 token。[S12][S21]

端点保存 `nodeKey` 与 `publicNode` 两部分：前者用于查找，后者维持公开返回值及节点可达性。移动到删除父节点时，应使用该变异路径的父节点语义对象，不能借归一化随意改成另一 wrapper 家族。

### 3.2 唯一端点事实源

建议内部结构如下，名称是设计名：

```text
RangeState
  rangeId, generation
  start: EndpointState
  end: EndpointState
  associatedSelections

EndpointState
  side, nodeKey, publicNode
  offsetValue 或 offsetLeafHandle
  membershipTicket

EndpointTicket
  rangeId, generation, side
  weakState
  bucketLink

NodeIndexState
  nodeKey, domParentKey
  directBucket
  subtreeEndpointCount
  activeChildren
  topologyCompleteness
```

Range 对象/其内部状态强持有真实端点节点；索引 ticket 仅弱指向 RangeState。NodeIndexState 的父子关系保存 token 或非 owning 元数据，不以强 wrapper 链保活整棵 detached 树。

现有 `_makeRange` 先登记 raw 对象、再返回 masked 对象；二者必须共用 RangeId，不能各登记两个端点。当前 getter 的 `_mode.kind==='node'` 会现算 offset，而常规路径读取 `_base`；有序索引不能按一种值排序、API 却返回另一种值。[S4]

建议采用内部提交函数：

```text
commitBoundaryPair(state, nextStart, nextEnd, cause)
```

公开 setter 先完成 WebIDL 转换、异常检查、跨根/顺序判定及必要的另一端折叠，然后调用此函数。DOM 变异直接提交规范计算出的结果，**不逐个调用公开 setStart/setEnd 代替内部更新**，以免中间态触发额外折叠。

提交操作维护新旧桶、祖先计数、两端状态、派生属性及 Selection 关联通知。过渡期可保留兼容槽，但所有内部写入须经同一入口；`_mode` 不得独立覆盖逻辑端点。`collapsed` 和 commonAncestorContainer 从该事实源派生。历史槽脱钩记录说明，这不是只为新索引准备的抽象问题。[S10]

### 3.3 最低接线清单

以下是本次静态阅读确认的写入站点，不宣称穷尽所有动态字符串写法：

| 路径 | 固定 main 的位置 | 接入要求 |
|---|---|---|
| document/new Range/iframe/XML 构造 | part06 12248、21705；part05 4577；part03 44536 | 初始化完成后统一发布两个端点 |
| setter/selectNode/selectNodeContents/collapse | part06 17044–17119 | 先算目标 pair，再统一提交 |
| cloneRange | part06 20087–20094 | 新 RangeId；不能共享 membership ticket |
| Data/Remove/Insert | part03 39055、39325、39539 | 迁移所有直接槽写；不再另扫旧表补偿 |
| splitText 三族 | part03 39776；part04 5531；part06 31587 | 特殊迁移与 generic insert/data 各执行规定步骤 |
| Selection/编辑补偿 | part06 20802 起；part01c 742–822 | 快照前解析当前端点，回写经统一入口 |
| document.open/write/close 的 body 替换 | 入库复核新增 k463；part03 显式/隐式 open 分支 [S30] | 旧拓扑清空前捕获；旧 body 与后代端点、选区和摘要一致维护 |

底层 `crates/dom/src/range.rs` 和 `dom_bindings/gc.rs` 不能自动代表 JS shim 已接入。当前热路在 JS shim；native GC 文件管理的是 V8 Node 包装器弱缓存等状态。[S3][S4][S5][S16][S26][S27][S28]

### 3.4 七项结构不变量

1. 每个已发布 live Range 恰有 start/end 两个有效 ticket，raw/masked 共享它们。
2. ticket 的 nodeKey、side、generation 与权威端点一致；迁出立即撤销旧 membership。
3. 子树计数等于登记端点计数，或在尚未清理弱死记录时保守高估；绝不低估活端点。
4. activeChildren 与普通 DOM 父子边对应；ShadowRoot 为该索引的一棵独立树根。
5. 树中的逻辑 offset 与所有公开/内部读取一致；lazy tag 下的比较也使用逻辑值。
6. 同一 primitive phase 对同一端点恰好生效一次；跨阶段合法的二次变换仍必须执行。
7. 索引没有额外的 Node→Range 强保活边，也不按年龄删除仍活 Range。

> **来源说明（第 3 章）**：包装、直接写点、既有槽及生命周期为源码事实 [S3][S4][S5][S16][S26][S28][S30]；历史经验为 [S10][S11][S22]；结构定义与不变量为作者方案。

## 4. DOM 变异协议：候选集合小，执行顺序仍完整

### 4.1 变异描述符与执行边界

在已有 mutator 的正确阶段捕获纯内部描述符：

```text
MutationDescriptor
  operationId, primitivePhase
  targetKey, oldParentKey, oldIndex
  newParentKey, insertionIndex, insertedCount
  dataOffset, removedCodeUnits, insertedCodeUnits
  oldTopologyVersion
```

所需字段按操作填写。Remove 使用断链前的父和 index；Insert 由 mutator 已知位置提供 index/count，避免索引内部反复读取 live childNodes 重找位置。这是本次接线需求，不扩展为 R140/v9 优化。

当前 R262 在删除前工作，R263 在插入后读取新父和 index。迁移时应逐个挂点核对：任何允许页面脚本、custom-element reaction、post-connection 或观察回调读取状态的边界之前，逻辑端点与索引必须一致；不能仅依赖“方法最终会调用一次调整”。[S3][S5]

建议顺序为：完成可能执行用户代码的参数转换和检查；捕获变异前状态；决定索引或兼容路径；按规范 primitive 更新端点与结构；关闭内部可变迭代窗口；最后按已有规范时序发布通知。复合操作使用多个 primitive phase，不能用一个全局“正在更新”布尔值把重入的合法变异跳过。

### 4.2 各变异的候选与数值变换

设端点为 `(v,x)`；p 是父节点，i 是规范要求的子节点索引，m 是插入节点数；文本替换使用已截断的实际删除长度 c，新增 UTF-16 code units 数为 l。下表是将规范与上游参考算法映射到索引的设计表达。[S8][S12]

| 操作 | 访问的索引 | 逻辑变换与顺序 |
|---|---|---|
| `insert(p,i,m)` | B(p) 的 `x>i` | `x←x+m`；`x=i` 不动；append 常可由 maxOffset 立即判空 |
| `remove(S,p,i)` | S 的稀疏祖先索引；B(p) 的 `x>i` | S 内端点迁为 `(p,i)`；父节点其余后缀减 1；迁入的 i 不再减 |
| `replaceData(t,o,c,l)` | B(t) | `x≤o` 不变；`o<x≤o+c` 收到 o；`x>o+c` 加 `l−c` |
| attached `splitText(t,q)` | B(t) 后缀；B(parent) 的特殊等值点 | generic 插入后，旧 t 上 `x>q` 迁到 `(newText,x−q)`；父端点 `x=index(t)+1` 再加 1；最后截掉旧 t 尾部 |
| detached `splitText(t,q)` | B(t) | 不执行迁入新 Text 的分支；旧文本尾部删除把超出 q 的端点收回 q |
| normalize 合并非空 Text t 到前兄弟 a | B(a)、B(t)、B(p) 的 `x=index(t)` | 记旧长度 L；追加数据；t 端点迁至 `(a,L+x)`，父等值端点迁至 `(a,L)`；最后 remove(t) |
| DocumentFragment 插入 | fragment 及其孩子的源索引；目标父桶 | 源孩子依规范逐个删除；目标父按实际 count 调整；抑制 observer 不抑制 Range 更新 |
| replaceChild / replace-all / textContent | 组合 primitive 的相应桶/子树 | 保留规范顺序，不能把复合操作只压成净 child-count 差 |
| attach detached 子树 | 目标父 offset 桶；带端点子树的祖先摘要 | 子树内部容器可能不变，但新祖先计数和 activeChildren 必须接入 |
| adopt / 跨文档移动 | 原树删除路径及新归属 | 有父先 remove；无父可保留端点容器；稳定 token 不变，归属与摘要更新 |
| moveBefore | old-parent remove 与 new-parent insert 的规范阶段 | 固定 DOM 快照的 move 明确调用 live-range pre-remove，不能假设普通 Range 跟随子树保留 |

normalize 中，空 Text 先走普通 remove，不先作为非空合并节点处理。对 `div` 的孩子 `[Text("a"), Text("")]`，从 `setStartBefore(empty)` 到 `(empty,0)` 的 Range 最终折叠于 `(div,1)`；若孩子为 `[Text("a"), Text(""), Text("b")]`，相同初态最终折叠于 `(firstText,1)`。这些是当前规范及补充 WPT 的期望值，不是本次 ZeroWeb 实测。[S12][S19]

普通 DOM 祖先关系不跨 `ShadowRoot.host`，也不沿 assignedSlot/composed tree。删除 host 时，shadow 内普通 Range 不能因错误的“祖先索引”被一并搬到 host 的父节点。Selection 跨 shadow 的准入和呈现另行处理。[S12][S13]

### 4.3 删除子树的批量维护

删除前沿 activeChildren 遍历 S 的已标记分支，取得直接桶中的 ticket，验证弱引用与 generation，形成容器迁移清单。快照或稳定游标必须允许元素从源桶移到目标桶而不会重复遍历。

令 V(S) 为本次在子树内访问的 ticket 总数，包含活端点和弱死占位；K 仍仅指必须迁移的活端点。首版逐条撤销/登记及清理的保守成本为 `O(P(S)+V(S)·(1+h+log(B+1))+父桶处理)`，应如实记录，不能在弱死占位未清理时把 V(S) 直接换成 K。可以进一步把计数维护按节点/路径汇总：S 内全部活端点迁到 p 时，p 及其以上祖先仍包含这些端点，总数没有因为迁移改变；清除 S 内标记子树并增加 B(p) 的直接计数即可，避免 K 次走到根。清理弱死占位造成的计数减少单独汇总。

即使父桶的数值更新可以 O(log B)，容器迁移仍至少需要处理 K 个活端点的语义引用。若目标桶逐叶插入，另计 K log B；只有实现并验证批量接入后，才可使用更优的批量复杂度。

### 4.4 兼容回退与异常

在任何端点被写入之前，依据身份和拓扑完整性决定路径。未知 wrapper 家族可进入显式 overflow 集合；目标范围无法证明时选择保守的更大候选集合，必要时完整慢扫。overflow 的数量 U、访问次数与 full-scan 次数都纳入验收，不能把它们藏在索引入口后面。

回退必须消费**当前逻辑端点**；已存在 lazy tag 时不能读旧 `_base`。不能先更新一半，再用旧算法把真实状态全调一遍。构造/索引维护失败也不得被广泛 try/catch 变成“空候选，继续执行”。为开发阶段保留结构一致性断言和明确诊断。

完整慢路径也必须通过统一内部提交入口更新端点、直接桶及已启用的祖先摘要。若该路径暂时不能维护这些结构，须在执行前把相应索引标为不可用，并在重建完成前持续使用完整慢路径；禁止一次慢路径返回后直接恢复查询陈旧索引。这是“indexed Data/Insert＋slow Remove”过渡模式的必要条件。

> **来源说明（第 4 章）**：变换语义由 [S8][S12][S20][S21] 支撑；现有 hook 时序来自 [S3][S5]；描述符、批量维护与回退协议为作者方案。没有实现或重入测试结果。

## 5. 惰性更新：延后物理下推，不延后逻辑结果

### 5.1 推荐的范围

第一版节点/祖先索引采用立即更新。第二阶段只对热点桶的 **offset 数值**采用 lazy tag，容器、publicNode、NodeKey、跨桶 membership、普通祖先关系和 Selection 关联仍立即更新。

这条边界让 GC 无须解析一条跨节点迁移日志，删除/再次变异也能从当前正确的桶找到端点。所谓惰性，是树内叶值尚未逐一写回；对外的逻辑端点在 DOM 操作发生时已经改变。

### 5.2 容器内有序树

桶可先有小型平铺形态和精确 min/max；选择大桶升级阈值属于将来实验参数，本文不指定“最优条目数”。有序形态使用支持 split/join 的平衡树，按 offset **非降序**排列，叶 ticket 有稳定句柄，允许多个端点拥有相同 offset。

每个内部节点存 subtree size、逻辑 min/max、必要的父/子链接及待下推变换。offset 变换可表达为 `x→a·x+b`，其中 a∈{0,1}；加法为 a=1，赋值为 a=0。组合顺序必须与 DOM primitive 顺序一致，树的 min/max 在挂 tag 时就更新，不能等读叶时才更新。

**插入：**

```text
(L, R) = splitByOffset(bucket, i)       // L: x ≤ i；R: x > i
applyAdd(R, insertedCount)
bucket = join(L, R)
```

**文本替换：**

```text
(L, rest) = splitByOffset(bucket, o)
(M, R) = splitByOffset(rest, o + c)
applyAssign(M, o)                      // o < x ≤ o+c
applyAdd(R, insertedLength - c)
bucket = join(L, M, R)
```

父节点删除是 `x>i` 后缀减 1，子树迁入 `(p,i)` 的成员另行立即登记。offset 合并后可能有大量等值点：若使用 `(offset, EndpointId)` 严格二级排序，简单 join 可能破坏等值 ID 顺序。推荐只要求 offset 非降序，以稳定叶句柄标识端点；若选择严格二级序，必须实现并验收等值组归并。

这类平衡树设计可把同桶 insert/remove-offset/replaceData 的数值处理做到 O(log B)，端点点读、移除和重新定位也需要 O(log B)。使用随机 treap 时只能宣称期望界；采用确定平衡结构时才讨论最坏界。这个数字不包含 K 个容器迁移、Selection 通知、身份解析、清理或未知域 U 的回退成本。

### 5.3 必须经过读取或迁移屏障的路径

| 消费方 | 要保证什么 |
|---|---|
| `start/endOffset`、`collapsed`、CAC | 从同一逻辑状态读；不能返回旧 base 或被 `_mode` 覆盖的值 |
| setters 与 boundary compare | 比较另一端之前解析旧值，确定最终 pair 后重登叶 |
| clone/extract/delete/insert/surround | 计算树操作范围前取当前端点；不能只包装 JS getter 而漏内部槽直读 |
| Range 字符串、几何、编辑命令 | DOM 操作范围和光标/绘制消费者同样走逻辑读取 |
| 下一个 mutation 的阈值切分 | 树的排序及 min/max 已代表当前值；不能以脏物理键作 `>i` 判断 |
| 跨桶迁移、split、normalize | 取旧桶已更新值，移除旧叶，再登记新容器；新叶不继承旧桶历史 |
| 回调/重入 | 可观察之前结构和逻辑状态一致；解析 lazy tag 不允许自行执行页面脚本 |
| 清理与回退 | 用叶句柄/generation 找当前成员；回退读取逻辑值，不再按旧 base 重放 |

把所有端点在每次操作后全部物化，会重新出现 O(E)。因此 `collapsed` 等派生量宜按单个 Range 的读取解析；有关联 Selection 的少量端点可在变异时立即解析，保障通知与呈现。

为取得这些端点，每个节点桶另设 selected-endpoint 目录，存关联 Selection 的弱引用及现有端点叶句柄，不复制独立端点状态，也不额外保活 Selection。该目录与 `associatedSelections` 在 addRange、removeAllRanges、替换关联和端点迁桶时同步维护。批量 offset 更新从目录取相关句柄，在变换前后读取逻辑值，再按规范处理通知；不为寻找选区扫描普通端点桶。设本次需要检查 A 个选区端点，额外成本为 O(A·log B) 加通知本身，而非隐藏在 O(log B) 数值变换中。文档级活动 Selection 登记可作为更简单的首版，只要其检查成本单独计入且不遍历普通 Range。

### 5.4 为什么暂不首选日志重放

节点局部 journal 需要每端点的入桶 epoch 和最后消费版本。日志不能是简单的累计 delta，因为 replaceData 有区间钳位；新建/迁入端点也不能重放其加入之前的历史。

设置日志长度上限 Lmax 只能限制单次重放长度，不能自动限制总成本：若 B 个未读端点阻止日志回收，flush 的直接实现可能要 O(B·Lmax)。长同步循环、每次变异后读所有 Range、频繁 setter 都可能消掉收益。未来若尝试，必须把追加、点读、setter、压实和清理合计计时，并与有序树和 eager 模式分别比较。

**接受准则：**只有“同容器数值修改多、点读相对少”且实际总成本降低时启用惰性阶段；没有证据时保留 eager 索引。结构性容器迁移日志、统一全 DOM journal 与动态 Euler 树暂不进入实施首批。

> **来源说明（第 5 章）**：区间语义来自 [S8][S12]，当前双重 offset 来源来自 [S4][S10]；树结构、屏障和 journal 比较均为作者方案及算法推导，未实现，未测常数开销。

## 6. Selection 与 GC：保持对象关系，再优化维护工作

### 6.1 Selection 保留同一 Range 与独立方向

Selection 规范要求 addRange 强持有关联 Range；DOM 变异或脚本修改该 Range 时，关联对象不能被偷偷替换，方向也有独立规则。当前 ZeroWeb `_ranges` 持有 Range，anchor/focus 却另存四个槽；R262 结束后还有单独 removal hook。[S4][S13]

Selection 继续强持原关联 Range 对象，并引用该对象唯一的 RangeState 和独立 direction；不得仅持有 RangeState 后按需重建公开 Range wrapper。anchor/focus 从同一对端点投影：forward 对应 start/end，backward 对应 end/start；directionless 按规范表达，不能用每次排序重新猜方向。Selection API 明确要求新建 Range 的操作仍按其规范执行，不能把所有操作都强制为原对象就地改写。

过渡阶段若保留现有保存槽，统一提交完成后一次同步它们。在新路径接管的变异上停用旧 `__zwSelectionFollowRemoval` 算术补偿，避免二次减 offset。混合模式按 primitive phase 明确谁是写者，而非两个机制都“保险执行”。

lazy offset 更新使用 §5.3 的选区端点目录获取相关句柄，读取最终值并同步投影，**不再对它们重复做加减，也不扫描整个普通端点桶来寻找选区**。Selection 的通知与 `selectionchange` 调度由变异决定，不能拖到首次 getter 才决定是否调度；派发继续使用规范规定的任务与去重机制。[S13]

索引在通知前结束可变迭代：先获取需要通知的关联集合，再调用可能清空 Selection/解除关联的代码。Servo 的 `associated_selections` 通知先收集 rooted SmallVec，以避开重新解除关联带来的借用问题，提供了直接的生命周期参考。[S18]

编辑器 `_zwJusMovePreservingRanges` 是单独的编辑语义：先快照、remove+insert、再 setStart/setEnd 恢复。新机制要在快照前解析 offset，并接受最后的明确重定位；不能把这一补偿策略扩展成所有 DOM `moveBefore` 的规则。[S26][S12]

### 6.2 GC 所有权图

下面是建议的强弱关系，属于作者设计：

```mermaid
flowchart TD
    P["页面引用"] --> R["Range 对象"]
    S["Selection"] --> R
    R --> T["RangeState"]
    T --> N["端点 Node 对象"]
    I["节点桶与祖先索引"] -. "弱 ticket" .-> T
```

关键要求是 Node/全局索引不能通过 `Set<Range>` 反向强保活页面已放弃的 Range。即使外层用 WeakMap，只要键是仍活的 body，桶值再强持 Range，泄漏关系仍然成立。

`new WeakRef` 和成功 `deref()` 都会将目标加入 kept-alive 集合；清理不能打断同步 ECMAScript 执行，GC 和 FinalizationRegistry 回调也没有定时必达保证。[S14][S15] 因此长同步测试窗口里 dead=0 不应直接解释成 GC 故障，索引收益必须在没有回收时仍成立。

### 6.3 生命周期规则

- **活性来源：**页面或 Selection 持有 Range，就必须保持其 live 行为；Range 可保持 detached 端点节点。`removeAllRanges()` 不等于销毁页面仍持有的 Range。
- **弱表内容：**ticket 和全局登记只弱持 RangeState；保留数值 ID、generation 和成员句柄用于撤销，不保留捕获 Range/Node 的清理闭包。
- **终结器：**FinalizationRegistry 的 heldValue 只含不保活目标的 ID/generation；回调仅入清理队列，采用幂等、版本校验的 unlink。不能把终结器完成作为语义前提。
- **查询清理：**命中桶时跳过弱死条目，并按预算撤销；维护游标不在每次 mutation 扫完整全局表。墓碑和计数高估纳入内存与访问量统计。
- **成员迁移：**setter、remove、split 等改变容器时立即撤销旧 ticket 的桶归属，不等 GC。
- **无隐式注销：**`Range.detach()` 维持规范 no-op，不能作为用户释放登记的提示。StaticRange 与控件 value 空间的 OpaqueRange 不进入该 DOM live 索引。[S4][S12]
- **无按年龄淘汰：**现有 `length>8192 → shift()` 可能丢掉仍活的最老 Range，是源码层面可构造的风险，本文未运行复现。新登记及正确性参考器都必须保留全部活 Range；容量压力只能清除已确认无效记录，或切换仍完整的慢路径。[S4]
- **文档/realm 销毁：**释放本域索引时要区分真不可达与外部仍可达的节点/Range；不能因某个包装器回收、旧 document 不再显示，就删除仍有观察者的逻辑节点登记。

应记录 live ticket、弱死占位、标记祖先节点、树节点、overflow 与清理队列的峰值。未运行测量前不给“每 Range 多少字节”或“内存下降多少”的数字。

> **来源说明（第 6 章）**：Selection 与 GC 规则为一手规范 [S13][S14][S15]；现有实现来自 [S4][S16][S26]，通知参考来自 [S18]；强弱关系图、清理策略和迁移安排为作者设计。8192 风险是代码推导，未实测。

## 7. 回归验收：参考状态、边界矩阵与现有 WPT

本章全部是拟验收项，当前状态均为**未执行**。

### 7.1 三类证据各有职责

1. **小规模语义差分。**用普通数据结构独立表示树、两端点、Selection 身份/方向，按规范与 pinned WPT 的参考算法计算结果。索引实现改变真实状态，参考器只改变独立镜像；两者逐 primitive 比较。不得让旧 adjust 再改一次真实 Range，把漏更新“修好”。
2. **现有行为对照。**保留同一源码基线的 eager 完整慢扫模式，与 direct、ancestor、lazy 阶段分别差分。参考登记不能沿用 8192 无条件淘汰。旧实现自身的已知差异单列，并用规范/浏览器参考判定，不把旧行为自动当真值。
3. **最终二进制验收。**关闭影子全扫、日志追踪及昂贵不变量检查后，使用冻结产物跑 WPT 与配对性能。诊断模式的运行时间不能入性能账。[S22][S23][S24]

每一步比较：start/end 的节点逻辑身份、公开 wrapper 身份、UTF-16/child offset、collapsed、CAC、Selection range 对象身份与方向/anchor/focus；并核对 DOM、副作用记录、异常和允许的事件时序。对跨引擎对照使用稳定测试节点标签，而各引擎内部仍单独断言 `===` 契约。

### 7.2 必须覆盖的定向回归矩阵

| ID | 场景 | 关键断言 |
|---|---|---|
| 01 | insert/remove 的阈值前、等值、后 | `>` 不是 `>=`；append 边界不误移 |
| 02 | replaceData 的 o、o+c、两侧；c=0、超长 count、空串 | 右闭区间钳到 o；使用实际截断 c |
| 03 | data/nodeValue/textContent 与 append/insert/delete/replaceData | 不同入口同一事实源；Text/Comment/PI/CDATA；UTF-16 补充平面字符 |
| 04 | 同 Range 两端同桶、跨桶；多个 Range 相同端点 | 每端恰一次；Range 之间互不串改 |
| 05 | setStart/End 跨根或跨另一端；转换/异常 | 按公开 API 折叠；失败请求不留下半登记；转换中的合法重入单列 |
| 06 | new Range/createRange/iframe/XML document/clone/collapse/selectNode | 初始化、克隆 ticket 独立；`_mode`、base、公开值一致 |
| 07 | 删除含深后代端点的子树，父 gap 同时存在 | 删除前拓扑正确；迁入 i 后不重复减一 |
| 08 | 一万个无端点兄弟中一个有端点分支 | 枚举 activeChildren，不扫全部 childNodes |
| 09 | 超过 128/512 层的深树 | 不继承缓存 walk 上限作语义上限；迭代维护/明确完整回退 |
| 10 | detached 子树带 Range，随后首次挂到活树 | 不改内部容器也必须更新新祖先摘要 |
| 11 | attached splitText：q=0/中间/末尾、父 gap=index+1 | 迁移 `>q`，父等值补偿一次；generic 阶段不漏不重 |
| 12 | detached splitText 后再插入新旧 Text | 分裂时不无条件迁入新节点；后续登记仍正确 |
| 13 | normalize 多段非空文本、前/中/尾空 Text | 按当前规范顺序；父等值端点在合并前迁移 |
| 14 | 空/多子 DocumentFragment，端点位于 fragment/孩子/目标父 | 源移除与目标 count 双侧正确；观察记录抑制不影响 Range |
| 15 | 同父重排、跨父移动、replaceChild、连续 replace-all；document.open/write/close 替换 body | index 采用各阶段正确坐标；不用净 delta 代替完整语义；旧 body 后代 Range/Selection 与摘要一致 |
| 16 | 带父/无父节点 adopt 到另一文档，随后再变异 | token 延续，归属与普通根更新；后续仍 live |
| 17 | raw/masked、handle、sel、named-prop 混合包装 | 匹配同逻辑节点，同时保留公开 wrapper 契约 |
| 18 | 旧 detached 树与新树同 selector、文本兄弟位移 | 不串代；不能将 parent/index 当永久节点身份 |
| 19 | 删除 host、slot 重分配、shadow 内变异 | 普通祖先索引不越 shadow 根；Selection 映射单独断言 |
| 20 | forward/backward/directionless Selection；直接修改关联 Range | getRangeAt 身份和方向正确；anchor/focus 同步 |
| 21 | selected 测试在本应可选时 rangeCount=0 | 定向测试必须失败，不能提前 return 冒充覆盖 |
| 22 | moveBefore 前已读与未读 Selection；编辑 retag/wrap/unwrap 序列 | API/视觉选区分别验证；编辑补偿不等同普通移动规则 |
| 23 | mutate→get→mutate→set→compare→clone，跨桶后继续变异 | 不漏 lazy 屏障，不重放前一桶历史 |
| 24 | CE 回调/MutationObserver 回调读取并再次变异 | 读不到半状态；索引迭代与通知无重入冲突 |
| 25 | 数组强持全部 8193、16384 个 Range；执行确实影响首尾端点的 DOM insert/remove/replaceData，再检查最早与最新 Range | 没有 age-based 淘汰；两端都正确；直接调用 Range setter 不能代替此验收 |
| 26 | 只有 Selection 持 Range；removeAllRanges 后页面仍持 Range | 活性正确；取消 Selection 不取消 Range 更新 |
| 27 | Range 唯一持有 detached 节点，随后丢弃 Range | 活时节点保留；死时索引不额外保活；GC 实验独立进行 |
| 28 | 弱死记录延迟清理、generation 复用、迟到 finalizer | 不删新 ticket；计数不低估；清理幂等 |
| 29 | StaticRange/OpaqueRange 与 live Range 并存；调用 detach | 仅 DOM live Range 接收变异；detach 不注销 |
| 30 | 零 Range、只建节点不建 Range；受污染原型与实例枚举 | 无 Range 时开销受控；内部 Map/数组操作可靠；不暴露可枚举内部槽 |

这里列出的数量是**测试设计清单**，不是新增通过数。异常、重入、GC 等需在合适的宿主测试环境验证；如果强制 GC 接口不可用，该项记录为未验证。模拟 weak-dead/generation 只能验证索引算法，不可代替真实 GC 可达性测试。

### 7.3 WPT 与规范版本分层

保持原 DOM pin 的 Range-mutations dataChange、replaceData、append/insert/deleteData、append/insert/remove/replaceChild、splitText、normalize、Range-adopt-test、Range-set/selectNode/clone 等范围。三腿 `dom/ranges + dom/nodes + domparsing` 延续 k445；新增 Selection 与相关 shadow/编辑序列作为索引必需的覆盖。[S1][S7][S8][S20][S21][S22]

当前上游 normalize 测试在 `4263bd9c59838bc6e38492aa86e23f721c7f6e9e` 更新，文件 blob 为 `1471d67a6cc90a4a94f335b404e380c1dd8cfb1b`；项目旧 pin 的 normalize blob 是 `c7248912ef20d06bddbf1fc20108acbe429e571c`。新用例明确覆盖尾部空 Text 与夹心空 Text 的 Range 差别。[S19][S20]

将新规范/上游用例作为**固定版本的补充集**，独立记录预期与既有缺口。不要为索引验收升级全仓 WPT_REV，也不要把补充集增长计为原 2808 页的完成收益。若暴露已有语义债，记录为独立问题；本次优化不能据此擅自扩大为一轮全面兼容修复。

### 7.4 通过标准

- 所有定向不变量与独立参考状态一致；已知旧实现偏差有规范锚和单独期望清单。
- 固定语料的共同实际执行键中，零未解释的 Pass→Fail、新超时、新异常、对象身份或事件顺序变化。
- 对 faster arm 新执行到的失败单独登记为“新增到达的失败”，不能当无回归证据，也不能未经配对复跑就记为性能改造引入的回归。
- 同时检查完整预期键清单与页面完成标记。只比较共同页或退出码，不能掩盖某条腿漏页、后缀未跑或 selected 分支空转。

> **来源说明（第 7 章）**：现有语料、选择分支与规范版本差异来自 [S7][S8][S19][S20][S21]；工程门禁来自 [S22][S23][S24][S25]；矩阵、参考器与通过标准均为拟验收设计，全部未执行。

## 8. 性能验收：证明工作减少，而非换到别处

### 8.1 只记录新算法自身的工作量

使用低成本内部计数验证算法，不另起 v9 的 MO/TextEls/live-NL 归因探针：

| 计数 | 用途 |
|---|---|
| candidateTicketsVisited / unaffectedWeakRefsDereferenced | 无关节点、无关 offset 是否仍被遍历 |
| bucketSize / maxBucketSize / affectedOffsets | 是否只把全局扫描换成大父节点桶扫描 |
| retargetedEndpoints / endpointWrites | K 与实际必要写入是否匹配，是否重复补偿 |
| ancestorNodesVisited / ancestorLinksChanged | 创建、setter、删除维护是否放大为 E×h |
| offsetTreeNodesVisited / materializedReads | lazy 树的切分/读取成本，以及全部读回的代价 |
| overflowVisited / fallbackFullScans | 身份不完整导致的隐藏扫描 |
| deadTicketsUnlinked / maintenanceWork | GC 清理是否迁入每次 mutation 热路 |
| peakTickets / peakMarkedNodes / peakTreeNodes | 内存与深树放大，不用推测字节数替代测量 |

计数构建仅验证工作量；正式时间与内存记录使用关闭影子检查的最终产物，另测计数开关开销，不能混用插桩与无插桩读数。

### 8.2 数据规模与负载形态

建议起始规模为 R=0、32、256、2048、8193、16384；树深 1、16、128、512、1024；宽树逐步增至十万孩子。它们是测试输入，执行时服从仓库资源守卫，并非本次跑出的规模或成绩。

| 负载 | 预期要证明的性质 |
|---|---|
| R 增长，但仅固定 2 个端点属于变异文本 | direct 模式的命中工作不随无关 R 线性增长 |
| R 全部强持有，历史端点集中 parent offset=0，反复在 0 插入 | 未受影响端点不逐条 deref；max/offset 索引有效 |
| 大父桶有混合 offset，只影响小后缀 | 有序桶按阈值定位，不能只为全部等值点特判 |
| 所有端点都确实受影响 | 展示真实最坏负载；立即迁移的 Ω(K) 不算算法失败 |
| 多次变异不读、每次变异后全读、只频繁 setter 三臂 | 分别测写入优势、读回代价和维护代价，不只展示有利分布 |
| 宽树仅一个有端点分支；深链少量端点 | activeChildren 剪枝、深度维护与迭代性 |
| 无父子树挂接/adopt；节点频繁换 wrapper | 身份与拓扑维护包含在账内，不仅测 adjust 主体 |
| 单个长同步 job；跨任务循环并触发受控 GC | 无 GC 时仍有算法收益，GC 时能回收而不丢活对象 |
| 不创建 Range 的真实 DOM 变异 | 新索引的无消费者快路径与附加元数据成本 |

每组报告 mutation、创建/setter、读取、清理的总工作和总用时；不允许只展示调整函数更快，而把读取或维护放在计时区外。

### 8.3 冻结二进制与整页协议

沿用 `scripts/zeroweb_binding_gate.py` 与既有冻结产物流程：绑定源码 commit/tree、所有改动 shim 及拼接入口的内容摘要、补丁摘要、实际执行二进制 SHA-256、构建 profile/features、runner 参数、WPT_REV、语料文件摘要、expected-keys 与输出原始日志。marker 是附加证据，不能替代完整源码—产物绑定。[S23][S24]

建议记录至少三组配对，顺序交错 A/B、B/A、A/B；若环境抖动改变结论才补采。两臂使用同机、同 CPU/亲和性/并行度/profile/页预算及 suite cap，独立构建目录。不要把一次更快或一次多跑几项作为结论。[S22][S25]

主目标页固定为未修改的 dataChange，另加 replaceData。记录：

- 每次实际运行的 expected manifest hash、到达/通过/失败/超时/未执行键数。
- 同页前缀的成对时间、整页完成时间与离散程度；不以 P 数比值冒充吞吐比。
- 构建与环境信息，进程树峰值内存、索引峰值记录数，回退及补充维护工作。
- 3 腿共同执行集的回归结果、全部目标页完成状态；Selection/shadow/编辑补充集单列。

**阶段目标：**候选访问规模不再随无关 R 增长，且把创建、读回、维护算入后没有抵消收益。

**最终目标：**同一 270 秒预算内，dataChange 每次都有正常完成标记，实际完整键清单与核定的 2808 生成清单一致，语义结果满足既定基线/期望；replaceData 及相关套件无新增回归。完成 2808 项不自动意味着 2808 Pass，仍须分别报告结果。

若仅完成更多前缀但仍超时，应报告“算法阶段有收益，整页目标未达成”；不能更换超时预算、删除未执行键、改分母或清空旧 Range 伪造目标达成。剩余非索引成本继续按既有 v9 任务处理。

> **来源说明（第 8 章）**：冻结绑定与配对纪律来自 [S22][S23][S24][S25]；规模、计数、重复次数与阶段/最终门均为拟验收要求，未运行。本文没有任何新吞吐、时延或内存数据。

## 9. 渐进实施与决策门

| 阶段 | 可独立审查的变化 | 进入下一阶段的条件 |
|---|---|---|
| 0：身份与状态 | stable NodeKey；raw/masked 共用 RangeState；统一 pair 提交；完整弱登记 | 构造/显式写入/split/编辑直写审计完成；参考器与不变量可用；8192 之外活性用例有判据 |
| 1：直接节点桶 | R260/R263 从目标桶取端点；未覆盖删除路径保留完整慢路径，并经统一入口维护索引或保持失效直到重建 | 无关 R 增长时目标桶访问量不增长；没有语义回归；fallback 覆盖可解释 |
| 2：稀疏祖先索引 | R262、attached/detached、adopt 与复合变异的祖先维护 | 宽树不扫空兄弟、深树不漏端点；计数/activeChildren 完整；Selection 与 GC 门齐备 |
| 3：热点桶 offset 树 | eager 有序形态，再独立开启 lazy add/assign | 读取、setter、维护和清理合计有收益；集中父桶反例与密集读反例都测过 |
| 4：正式记账 | 固定语料与最终字节的成对 WPT；报告完整键与真实时间/内存 | dataChange 完整完成目标满足；replaceData、三腿及新增关联面无未解释回归 |

不要把全部层叠成一个难以归因的补丁。开发模式可分别选择 complete-scan、direct、ancestor、lazy；默认只在初始化时选择，不能在存在 pending tag 时直接切回旧 base 槽。若确需热切换，先解析所有活端点并重建目标结构，再发布新模式。

保留 k445 缓存用于兼容或慢路径，本次不以“再缓存一层”作为改造内容。实现可抽出职责清楚的内部模块，但要遵守 shim 的实际闭包拼接边界：part01–part06 与后续全局分片并非任意互见；新增模块必须在真实执行体中验明接线。[S22]

### 推荐决策

**后续建议从阶段 0 和 1 开始实施；本次结论支持这一技术方向，尚不能判断能否达到 270 秒目标。** 阶段 2 是删除热路摆脱全表扫描的必要部分；阶段 3 是否值得默认开启，由同桶集中程度与完整读写成本决定。

如果阶段 1–2 已使完整页面稳定达标，可以停止引入更复杂的惰性结构；若仍被大父桶拖慢，再进入阶段 3。若候选访问已经很小而整页仍截断，继续沿既有 v9 任务处理剩余成本，不扩张端点索引的职责。

> **来源说明（第 9 章）**：闭包与门禁约束来自 [S22]；阶段划分、开关和停止条件为作者建议，各实现阶段与运行验收均未执行。

## 附录 A：研究边界与尚未解决的问题

| 维度 | 本次范围 |
|---|---|
| What / Why | 用增量端点索引减少 Range 变异的无关扫描；保持 DOM/Selection/GC 契约 |
| Where / Who | ZeroWeb JS DOM shim，供架构决策与后续并行实现者使用 |
| When | k445 历史结果＋本次固定 main；规范固定到 DOM ba5309d、Selection 2026-06-11 WD；补充 WPT 单独锁版 |
| How | 固定源码阅读、跨模块核对、规范与上游参考测试、算法反例与验收设计 |
| 排除项 | 重做 k445 缓存；v9 的 MO/TextEls/R140 归因；修改引擎、测试或构建配置；新性能实测 |

待实施时核实的事项：

1. selector/text 视图所有包装族能否取得稳定底层 NodeKey；如果不能，overflow 的实际比例是多少。
2. 当前数据流下有多少历史端点集中到 body/其他父桶，offset 分布如何；本文只有可构造的反例，没有分布实测。
3. 所有 mutation 来源是否在脚本重入前调用同一索引维护层，特别是宿主回放、streaming、normalize 与编辑补偿。
4. eager 索引的创建/setter/祖先维护常数，以及 lazy 读取与树节点分配成本。
5. 长同步页中索引记录和 wrapper/GC 的实际保留情况；不存在本文可引用的新增内存测量。
6. 270 秒内完整完成 dataChange 的剩余预算是否由其他热路主导。

检查状态：固定版本与三段 adjust 恒等比较已完成；规范/代码/测试的交叉核对已完成；架构与验收已给出；源码实现、运行验收、性能收益、GC 回收行为均未验证。

## 附录 B：参考资料与可复核位置

除另有注明，ZeroWeb 链接均固定到 `bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a`。行号仅用于本快照定位。源码路径与函数名是引用依据，本文没有复制完整项目代码进入交付文件。

| 编号 | 来源 | 类型与用途 |
|---|---|---|
| S1 | [k445 提交 bce482fd4](https://github.com/leizongmin/ZeroWeb/commit/bce482fd40aff93108266067bc863b9c600853aa) | 一手提交与历史测量记录；本次读取 diff 与元数据 |
| S2 | [Range 热路径技术总结](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/performance/2026-12/2026-12-19-range-mutation-hotpath-keyed-cache-chain-memo.md) | blob `ba81a9cc83e4b23b008c6943b8629b7e75a16f91`；缓存、探针与 v9 边界 |
| S3 | [part03.js](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part03.js) | R260 L38933、R262 L39074、R263 L39367；split L39776；一手源码 |
| S4 | [part06.js](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part06.js) | `_makeRange` L16988；offset L20479；弱表 L20551；Selection L20802 起；StaticRange L21754；mask L31183 |
| S5 | [part04.js](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part04.js) | proxy mutator 与 splitText L5531；一手源码 |
| S6 | [wptfyi-dom 控制面](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/goal/wptfyi-dom/master.md) | L34 k445 收账、L36 sizing；历史记录，不是本次复跑 |
| S7 | [DOM 语料导入脚本](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/tests/wpt-runner/scripts/fetch-dom-subset.sh) | WPT pin `92cf24df3e2ae47139c3c9b94fc05fb6ba369225`；不是同仓 fetch/range 的 HTTP Range 脚本 |
| S8 | [pinned Range-mutations.js](https://github.com/web-platform-tests/wpt/blob/92cf24df3e2ae47139c3c9b94fc05fb6ba369225/dom/ranges/Range-mutations.js) | blob `23c013ac6a1d7a1563739afe50f151af49b4ffa6`；参考算法、selected 早退、2808 静态生成数 |
| S9 | [pinned dom/common.js](https://github.com/web-platform-tests/wpt/blob/92cf24df3e2ae47139c3c9b94fc05fb6ba369225/dom/common.js) | blob `97d7da542bc74d6a4c0b60eb84b529d0435908be`；setupRangeTests 重建树 |
| S10 | [Range 位移槽与面值脱钩记录](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-11/2026-11-14-range-slot-desync-reanchor.md) | 仓库经验：孤立页与编辑序列不同，统一状态的重要性 |
| S11 | [DOM wrapper 家族身份记录](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-10/2026-10-14-js-dom-wrapper-family-identity.md) | 一手工程记录：匹配归一与返回原对象 |
| S12 | [WHATWG DOM 固定快照 ba5309d](https://dom.spec.whatwg.org/commit-snapshots/ba5309d37abe7f9e12838eb2239830ac40b57f9b/) | 官方规范；insert/remove/live-range-pre-remove/replace data/split/normalize/adopt/move/StaticRange/detach |
| S13 | [Selection API 2026-06-11 WD](https://www.w3.org/TR/2026/WD-selection-api-20260611/)；[编辑草案](https://w3c.github.io/selection-api/) | 官方规范；Range 强引用、身份、方向、shadow 映射、selectionchange |
| S14 | [ECMAScript WeakRef 构造与 deref](https://tc39.es/ecma262/multipage/managing-memory.html#sec-weakref.prototype.deref) | 官方规范；AddToKeptObjects，读取于 2026-12-20 |
| S15 | [ECMAScript 弱引用执行模型](https://tc39.es/ecma262/multipage/executable-code-and-execution-contexts.html#sec-weakref-execution) | 官方规范；kept-alive、可选 cleanup、同步执行边界，读取于 2026-12-20 |
| S16 | [native DOM gc.rs](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/dom_bindings/gc.rs) | 一手源码；NodeId/V8 Weak 缓存，与 shim Range 登记不同层 |
| S17 | [Blink document.cc](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/third_party/blink/renderer/core/dom/document.cc) | 读取于 2026-12-20，blob `dcff512fc4ee409a04103fa482ab4c5ab147c971`；ranges_ 遍历；链接为移动分支 |
| S18 | [Servo Range 固定源码](https://github.com/servo/servo/blob/1fc3094711fe79a15ecccfc15110725bef5b3521/components/script/dom/range/range.rs) | blob `3c6a3aef9c1d0da0c4f29f89d0cf6f1c01b31b08`；弱登记、owner-document 迁移、Selection 通知重入 |
| S19 | [更新后的 WPT normalize](https://github.com/web-platform-tests/wpt/blob/4263bd9c59838bc6e38492aa86e23f721c7f6e9e/dom/ranges/Range-mutations-normalize.html) | blob `1471d67a6cc90a4a94f335b404e380c1dd8cfb1b`；补充集，不能混进旧 pin 分母 |
| S20 | [旧 pin 的 WPT normalize](https://github.com/web-platform-tests/wpt/blob/92cf24df3e2ae47139c3c9b94fc05fb6ba369225/dom/ranges/Range-mutations-normalize.html) | blob `c7248912ef20d06bddbf1fc20108acbe429e571c`；版本差异核对 |
| S21 | [pinned Range-adopt-test](https://github.com/web-platform-tests/wpt/blob/92cf24df3e2ae47139c3c9b94fc05fb6ba369225/dom/ranges/Range-adopt-test.html) | blob `3735fc38fdb122b52c815106891dfc47e85a4fa7`；有父/无父容器迁移 |
| S22 | [ZeroWeb 工程指南](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/.agents/skills/zeroweb-guidelines/SKILL.md) | #11 配对、#26 trap、#28 执行体、#32 wrapper、#39 恰集、#40 内部槽、#44 profile、#47 闭包 |
| S23 | [zeroweb_binding_gate.py](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/scripts/zeroweb_binding_gate.py) | 既有源码/产物/结果绑定工具；本文未运行 |
| S24 | [冻结二进制漏 hunk 记录](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/learnings/bugs/2026-12/2026-12-11-frozen-bin-partial-hunk-drift-extraction.md) | 冻结源码字节核验的已有经验 |
| S25 | [命令与质量门禁](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/docs/engineering/quality-gates.md) | 资源守卫、作用域与实际验证要求 |
| S26 | [part01c.js 编辑补偿](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part01c.js) | `_zwJusMovePreservingRanges` L742–822；快照、移动、公开回写 |
| S27 | [Rust DOM range.rs](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/dom/src/range.rs) | 独立 DOM Range 结构；不等同本次 JS 热路径 |
| S28 | [part05.js](https://github.com/leizongmin/ZeroWeb/blob/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a/crates/engine/src/js_dom_shim/part05.js) | iframe createRange L4577；文本 childIndex 重写及 live-list 包装 |
| S29 | [研究快照至入库复核快照的差异](https://github.com/leizongmin/ZeroWeb/compare/bd4ecb3b686351256cd3bb964bf1a0eaf49ac56a...6da4ed74abe5b29ad8fd6672d895d694c4d71357) | 新增 6 提交；Range 四区块及 part06、k445 memo 未变；原固定引用继续有效 |
| S30 | [k463 document.open/write/close body 替换](https://github.com/leizongmin/ZeroWeb/commit/c24fa2001da84ae58363ff6a7e494fefdea60284) | 仅用于新增变异来源审计；本次未运行其 Range/Selection 回归 |
