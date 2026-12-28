# StyleSystem impl-010 候选压缩 RFC（立项请求）

状态：立项请求（待拍板） | 日期：2026-12-26 | 作者：perf 会话（归因数据链见 learnings 2026-12-24 bilibili 卷）

## 问题

bilibili 装载窗每次全量级联 `compute_styles`（persisted StyleSystem）**match 段 72-85ms/次，每 load 发生 6-7 次 ≈ 450-600ms**——load 窗 ~3.9s 的最大可削减单块。经 ZW_INNERTEXT_STAGE_FILE + [style-dfs] 普查（`37b6313fa` 仪器）：

- 元素 1861-1925/代；**候选 15,983/代（8.3/元素）**；walk（匹配收集）48-72ms
- **候选命中率仅 31.3%**——69%（~11k 次/代）候选判定为白费
- **来源桶全景（普查展开完成，2026-12-26 补）**：
  | 桶 | 计数/代 | 占比 |
  |---|---|---|
  | **univ_hinted（右端 universal 祖先提示）** | **9,423** | **58.9%** |
  | hinted | 3,350 | 21.0% |
  | universal | 1,960 | 12.3% |
  | tagged | 730 | 4.6% |
  | classes | 433 | 2.7% |
  | univ_attr | 156 | 1.0% |
  | ids | 1 | ~0% |

- **per-bucket hit 率普查（第①步完成二，BHITS 探针）**：universal ~100%（候选≈命中，不可压）、classes 71.2%、tagged 68.9%、hinted 43.2%、ids 0%、**univ_hinted 9.8%**（5,686 候选仅 555 命中）、univ_attr 4.6%——**univ_hinted 桶 90% 判定为白费**，压缩方向定量确认。
- **per-hint-key 细分（第①步完成三，UH_CENSUS 探针）**：univ_hinted 内部按祖先提示键聚合——**Top-2 class 提示键（0x5ec9dd1948951d39 / 0x7214997f83f34938）合计 8,364 候选/代、命中 0（0.0%）**，占全 walk 判定 ~53%；第 3 键（0xe4f9f7547fdacd73）540 候选 100% 命中（真有效）。白费判定集中度极高——**键级跳过（per-key 负缓存 + 信用制恢复观察窗）可无损覆盖 8.4k 判定/代**。
- **键名归因（UH_CENSUS 名字捕获，2026-12-26）**：Top-2 零命中键 = **`.win`（5,265 候选 0 命中）与 `.container`（2,780 候选 0 命中）**——bilibili 页面外壳容器的祖先提示族 = **死选择器族**（CSS 中以 .win/.container 为祖先提示的规则从不匹配任何元素）。对照组 `.bili-header` 540 候选 100% 命中（提示机制有效）。其余零命中面：channel-items/header-channel 系容器 class。
- **语义升级**：per-generation hit=0 的 univ_hinted 键 ≈ **死规则检出**（而非自适应风险跳过）——跳过误差 = CSS 变更复活死规则的迟来首命中（低概率 + 信用制恢复窗覆盖）。impl-010 实装风险较原判进一步下调。
- **html5ever 0.9s 归因否定（parse 探针实测，2026-12-26）**：parse_html 全量重建路径探针实测 **7 parses/load / 22ms 总量（3.1ms/次）**——旧「线程级 CPU 差分 0.9s = html5ever 解析」归因错误（第二线程 CPU 含快照序列化/其他工作，非纯解析）。**解析不是显著成本块，剩余收敛清单修正**：bundle 串行链 1.6s + view slot 换代重建（parse 22ms + cascade ~600ms，键级跳过后 match 残差）+ StyleSystem match 既有层——「增量解析复用」方向撤销（无 0.9s 可复用）。
- **uh_note_css_epoch 接线完成**（compute_styles_for_doc_full 汇点）：css 文本指纹 ^ 表数形状 → 跳过表换代全清（规则集 epoch）。全量 lib 116 失败集零差异；真页 elements 1876/loadMs 5606 正常带。
- **实装定谳（键级跳过 default-ON，2026-12-26）**：UHSkipState 状态机（streaks/skipped/观察窗轮转 + css 指纹换代全清）经 matcher thread_local 探针闭包门控 univ_hinted 采集（compute_styles_with_shadow 入口单咽喉点安装，作用域 Drop 自拆）。三验收面：全量 lib 116 失败集零差异、elements 1832-1869 正常带、Bilibili 探针 `b_univ_hinted` 命中 5,686→544（白费判定消除实证）。
- **loadMs 同批相邻对照**：default-ON 3 窗 5475/5585/5635（中位 5585）vs default-OFF 3 窗 5725/5621/5565（中位 5621）= **-36ms**——仪器级 -113ms/次级联仅部分转化（部分全量级联在 load 串行链外/瞬态窗），方向正确幅度温和。
- **重大方法论发现（诊断探针开销污染跨态对比）**：ZW_INNERTEXT_STAGE_MS=1 诊断探针自身开销 ~130-220ms/compute（DFS 计数 + UH_CENSUS Mutex + 文件 IO），曾致三重误判——①跳过态 match 96-186ms 被误读「负优化 vs 基线 72-85ms」（实为**无探针基线 vs 有探针跳过**的错位对比）；②「系统漂移」假说（探针关后 loadMs 回基线证伪）；③drain-sync 实验的 match 判读同受污染。**修正方法论：跨态比较必须同探针态差分**——同探针下跳过 96-186 vs 全探测 209-310 = **-113ms/次级联真实正收益**。生产默认不设诊断 env，探针开销不入生产路径。
- **epoch 换代频次普查（3 装载窗 × 8 代逐代分类，2026-12-26 补）**：每窗恰 1 次 css epoch 换代（表形状变化——页面动态样式注入）；**换代时点主导装载窗总 match 成本**——W2（gen 8 才换代）总 match 927ms vs W3（gen 4 即换代）1770ms，差 843ms；epoch 后每代回归全探测 +120~200ms。skip 活跃代占比 3/8~7/8 随换代时点浮动。**epoch 粒度细化（规则集 diff 替代全清）杠杆定谳：-300~-600ms/装载窗，与键级跳过同量级**——impl-010 后续主攻方向修正为 epoch 细分（原「cand_build 压缩」降级）。
- **epoch 细化多窗验证（3 装载窗，2026-12-26 补）**：W1 全 8 代 skip 活跃（total_match 981ms——细化消除换代回归实证）；W2 4/8（epoch gen 5）；W3 2/8 但 **elements=2434（bilibili 大页面变体，match 按元素数等比放大，非回归）**。loadMs 三窗 5825/5984/5957（带内）。**skip 代 match 84-136ms vs 全探测代 201-336ms（同窗同元素差分）= 每代 -117~-200ms 稳定复现** ✓。K2/M2 负优化已回退（M=2 紧轮转重观察成本主导，定谳入档）。
- **环境恢复 + 干净基线复验（2026-12-26 终）**：主 checkout 多会话并发写冲突（callbacks/selector_match 字节级损坏 + 40+ 文件混合态）已全量恢复 origin 最新（损坏态字节备份 target/wip-backup/）。恢复后干净态：全量 lib **116 失败集与基线完全一致**（恢复中间态曾出现 132 为混合态数字，无对照意义）；真页 **loadMs 5097（历史最低单窗）/ elements 1798**——impl-010 全链 + 协作者动画修复批次的合成态首窗。epoch 细化多窗：981/1544/2108 + 834/981（后续窗）total_match，同窗差分 skip 代 -117~-200ms/代稳定复现。
- **真页 epoch 换代行为复验（uh_note 接线后，2026-12-26）**：装载窗 gen 1-5 跳过稳定（match 101-133ms，univ_hinted hits 544/代恒定——css epoch 未误清 ✓），gen 6-8 **css epoch 换代清除触发 → 回归全探测（match 247-284ms）**——页面动态样式注入（表形状变化）按设计触发规则集 epoch 重观察，正确性优先。跳过收益窗 = 换代前 generations；K=3 重接入需 3 代零命中，窗内是否回跳过取决于后续换代频次。**epoch 清除粒度（全清 → 规则集 diff 细分）为后续可选优化**。
- **压缩设计具体化（impl-010 主体）**：per-key 信用制——hit=0 持续 K 代 → 该 hint key 移入代际跳过表；每 M 代放 1 个 key 回观察窗（正确性恢复有界）。跳过误差 = 错过迟来首命中（有界恢复覆盖）。工期 ~1 周（状态机 + 观察窗 + 回归面）。
- **收益估算精化**：univ_hinted 桶精化（更强祖先提示键：后代链指纹/多级键）砍 90% 白费候选 → walk 判定量 -46% → match 段估 **-35~-50ms/次 × 6-7 代 ≈ -250~-350ms/load 窗**（原估 -200~-300ms，上修）。
- **普查结论（第①步完成）**：`univ_hinted` 桶占候选 **58.9% 绝对主体**——右端 universal 选择器（如 `.x *`、`body *` 族）的祖先提示判定为每元素 5+ 候选的主源。定向压缩收益排序修正：**univ_hinted 精化 ≫ universal 分槽 > 右端过滤**。univ_hinted 判定若命中比例显著低于 31.3% 均值（待 per-bucket hit 细分），压缩杠杆上限 ~9.4k 判定/代。

既有优化层（CascadeCache 哈希桶、候选提示桶、S11 元素键缓存）后的残差——增量削减须动候选生成本体。

## 方向（impl-010：候选压缩）

成本模型：`walk = 候选数 × 单候选判定`。压缩候选数：

1. **univ_hinted/univ_attr 桶普查展开**（先做，数据缺口）：本轮 sink 未拆两桶；若两者占比 >30%，定向压缩收益最大。
2. **右端过滤强化**：右端为 id/class 的选择器提前按元素指纹剔除（现有 hinted 桶的精化）。
3. **universal 桶分流**：universal 候选（* / 继承面）按声明是否影响几何/布局分槽，gBCR/gCS 路径跳过非几何槽。

## 预估杠杆

候选压缩 -40%~-60% → walk 同比降 → 全量级联 **-30~-45ms/次 × 6-7 代 ≈ -200~-300ms/load 窗**。叠加 drain 频次不变前提下与增量级联路径正交。

## 风险与验证面

- 选择器匹配正确性：候选压缩漏配 = 错样式（零容忍）。验证面 = WPT 全量 + 全量 lib 失败集对比（116 基线法）+ **真页 elements 快照（~1800 带新增常驻）** + bilibili 探针（ens_cascade/gcs_total 时序）。
- 工期估：普查展开 1-2 天；右端过滤 1 周；universal 分槽 1-2 周（含验证）。合计 2-3 周。

## 依赖

无外部依赖。`DFS_DIAG_*` 普查静态量已就位（本轮文件面 `32d4f80ad`/`37b6313fa` 已合），普查展开即出数。

## 请求

批准立项 → 按上述三步推进，每步经双验收面（全量 lib 失败集 + 真页 elements）guard PASS 推送 main。

## 补充归因（2026-12-26 bilibili 装载窗实测，ZeroWeb-2 副本）

本节为后续会话提供 2026-12-26 真页数据弹药（ZW_INNERTEXT_STAGE_MS=1 + ZW_INNERTEXT_STAGE_FILE 采集，loadMs 4585 / elements 1873 窗）：

**级联分段（11 次全量级联逐次）**：match_ms = 1/68/100/133/130/97/244/182/268/308/247（合计 **1778ms**），memo_ms ≤14、collect_ms ≈0——**match 独占级联成本**，且随元素增长单调上行（68→308ms/次）。inc 级联另有 ~300ms。级联总盘 ~2.1s/窗。

**walk 内部（style-dfs 诊断）**：elems 670-677、walk_us ≈33.7ms/cascade、cand_per_elem 6-8、**hit_pct 仅 37-54%**（候选评估一半 miss）。候选桶构成：src_universal 706-713、**src_univ_hinted 1313→3224 暴涨**（刀 5 提取生效面）、src_hinted 1525、src_tagged 365-378、src_classes 130。uh 普查样本：`win` cand=1911 hit=4（0.2%——键级跳过轮转面）、`bili-header` 350/350（100% 真 hit）。

**两通道 ensure 无双付（同日定谳）**：`ens_early_exit` 2886 vs `ens_work_enter` 22——rect/gCS 两通道同槽共享正常，每代际只付一次重建（gcs_ensure 387ms = gCS 先到的代际分摊；view_ensure 488ms = rect 先到部分）。**gcs_ensure 578ms"双付"假说证伪**，~900ms/窗 ensure = 每代际级联+重放真实本体。gcs_lookup 仅 0.034ms/22 次——串化/解析可忽略。

**视图身份传递（5ae022cc7）**：viewnone/findmiss 49 次 → idtransfer 43 次（88%，NodeId slotmap 稳定性契约：同基座解析同 id 分配、删除不复用）；h_sel_slot 58 → 7 次。几何仍取 pending 应用后视图布局——write-read 契约不受影响。

**对三步路径的修正意见**：match 独占 + universal 系候选占 66%（src_universal+univ_hinted / cand_total）+ hit_pct<55% 三项数据支持把「右端过滤」与「universal 分槽」合并推进——universal 平桶剩余 ~706 条（无右端主键可提取，普查测试 `p_g2b_univ_hint_census` 已分类形状）为 walk 主项的最后一块。drain 每候选 matches_selector 全匹配（1.4% 命中率）是下一步削减的直接靶面。

## 刀 7/8 后 bhits 归因（2026-12-26 第二批实测，elems 1880 全量级联）

刀 7（裸 `*` 直判）+ 刀 8（直判充分型）落地后的分桶命中普查（BHITS 16 槽）：

- **flat universal 桶近乎清空**：src_universal 706 → **36**（刀 5 提取 + 刀 7 直判分流生效）✓
- **univ_hinted 桶成为绝对主项**：src_univ_hinted **8540-9070（占候选 58%）**，命中仅 607-620——**命中率 ~7%，92.9% 候选评估纯浪费**（每全量级联 ~7900 次 matches_selector 白跑）。刀 9 直接靶面。
- hinted 桶次之：3193-3301 候选 / 1446-1449 命中（~55% 浪费）。
- match_ms 286ms/次 @ elems 1880（cut 7 前 308 @ 1873——刀 7/8 合计温和削减 ~10-15%）。

**刀 9 设计输入**：univ_hinted 剩余形状 = 刀 8 充分型（`.a *` 系）之外的多 compound / prefix 多子类 / 尾非裸形态——hint 命中（祖先必要条件满足）后全匹配仍失败的**失败原因分布**未普查。下一步 = 以 `p_g2b_univ_hint_census` 扩展 univ_hinted 桶剩余条目的 sub_kind 分类（真 CSS 393KB 已存 `target/bili-main.css`），按形状频率定直判/预筛扩展面。管道面（BHITS 16 槽、直判 drain 通道、单选择器守卫）刀 7/8 已全部就位，新桶即插即用。

## 环境事件记录（2026-12-26 晚）：env 诊断组合崩溃时序敏感

ZW_INNERTEXT_STAGE_MS=1（诊断路径）+ bilibili 真页装载在当前 HEAD 稳定触发渲染进程静默死亡（IPC `failed to fill whole buffer`，无 panic 行——renderer stderr 未转发）：4/4 失败；无探针同代码 2/2 成功（5007/1883、4536/1867）。**控制实验**：还原至刀 8 态（不含刀 9）+ env 同样失败——与刀 9/8 代码无关。判读：诊断计时开销改变线程交错 → 当前 HEAD 潜在竞态显形（协作者 animation/text-box 批次嫌疑最大，其行为测试存在 2 项预存红）。**后续会话前置任务**：渲染进程 stderr 转发（诊断盲区）+ 竞态定位。刀 9 代码本身经 matcher 差分（398/2 基线）+ 全量 lib（4871/131）+ 无探针真页多窗验证健康。


## 刀 9 pc 种别普查（2026-12-26）：univ_hinted 预筛空间收割完毕的判据

uni_pc 尾伪类细分（393KB 真 CSS，60 条 univ_hinted 条目）：**:nth-of-type(N) 47 条（78%）**（b 偏移 5-35 各式 + 负 a 循环形）+ :first-child 1 条 + uni_attr 5 条 + uni_bare 8 条。nth-of-type 匹配需元素同 tag 位次计算（O(兄弟数)）——无廉价充分条件（位次计算成本抵消跳过收益），**预筛 ROI 判定为低，直判/预筛空间已收割完毕**。

**战役结论**：impl010 候选压缩在 univ_hinted 面的可达削减已由刀 5（hint 提取 411/930）+ 刀 8（充分型直判）+ 刀 9（pc/attr 预筛分流）完成；剩余 3565 候选为 nth-of-type 结构评估本体 + 多 compound 全匹配本体——进一步削减需增量级联/增量布局架构工程（另立战役）。match 本体 131ms/次 × ~13 级联 ≈ 1.7s/窗的下一阶段 = 级联调度层（跨代 diff 增量级联）。
## match_ms 稳定多窗测量（BHITS 修复后）与增量级联覆盖率评估（2026-12-26 深夜）

**稳定测量确立**（env 诊断组合双窗，BHITS 越界修复后）：mw1 = 9 级联 / match_sum 974ms（均值 108ms）；mw2 = 9 级联 / 1017ms（均值 113ms）——**方差 ±5ms**。按元素归一 0.79-0.86 ms/e vs cut 7 前 0.95（-17~24% 跨变体确认）。刀 7/8/9 净削减定稿：**match -24%（1778→974-1017ms/窗）**。

**增量级联覆盖率评估（立项替代方案）**：增量级联架构**已存在**（chained ensure 路径：ens_cascade_inc ~40-50ms/次 vs 全量 70-130ms/次）——当前覆盖率 = inc 5-8 次 / 工作 ensure 22 次中全量 9-10 次。**剩余全量回退位点普查**（rposition 修复后）：`sync_none_1_q` ×3 = 槽推进与下一批 drain 发布之间的时序窗（行为正确性所需，**判定：基本不可约**——除非 eager drain 行为变更）；`sync_none_3_ret` ×1 = 链未达当前快照；`sync_none_6_q`/`8_q` 各 ×1 = `_hv_apply_drain_slice` 应用失败（**根因未查——下一个有界靶面**）。预估：6_q/8_q/3_ret 修复后 3-5 次全量转增量 ≈ **+150-350ms/窗**。

**下一有界靶面**：`_hv_apply_drain_slice` 返回 None 的失败原因（6_q/8_q 两位点）——在位点加原因计数即可定位（返回 None 的分支枚举）。univ_hinted 剩余候选为 nth-of-type 结构本体（普查已定谳预筛 ROI 低），不再投入。

## apply_collect_none 根因定谳（2026-12-26 深夜，归因链闭合）

env 组合实测（4299/1867 窗）：`apply_collect_none` ×1 与 `collect_none_selmiss` ×1 同窗 1:1 对应——**apply 失败原因 = selmiss（记录切片 mutation 的选择器在视图 doc 解析 miss）**，编号显式分支（collect_none_1..19）零触发、style/meta 零触发。与查询路径 findmiss 同族（身份漂移），但**修复路径不同**：查询侧身份传递（88%）作用于查询选择器；记录切片的 mutation 目标选择器派生自旧 doc 结构，replay 结构变异后身份链漂移——修复需 **mutation 目标级身份映射**（replay 前后 NodeId 对应表），属架构深水区（≈70-130ms/窗的全量回退保留，语义正确）。

**归因链闭合判定**：drain_sync_fail 7 次/窗的构成为 1_q 时序窗×3（不可约）+ 5_ret epoch 残留×1（start_v 契约靶面，跨 crate）+ 3_ret×1 + apply selmiss×1（身份漂移深水区）+ 8_q×1。**全部位点已归因且语义正确**（全量回退 = 行为正确的兜底，非 bug）。增量级联覆盖率提升的剩余空间 = start_v 契约 + mutation 身份映射两项架构工程，候选压缩战役（刀 5-9b）在该面的可达成削减已全部落地。

## sync_none_5 判定修正（2026-12-26 终局）：start_v 契约非杠杆，移出路线图

早前入档的「start_v 跨 crate 契约 ~70ms/窗」设计基于误读，本轮澄清：渲染器 mutation 队列为 **drain 整队清空 + regrow 型**（`apply_recorded_mutations` 的 `drain(..)`），每批 drain 记录的 mutations 都从当 epoch 队列 0 起算——slot 的 prev_v 与 chain[0].mutations.len() 仅在**同 epoch** 内可比较；跨 epoch 时 prev_v（旧 epoch 计数）> len（新 epoch 批量）恒成立，sync 回全量级联是**语义正确的跨代兜底**（slot doc 的重放状态属旧 epoch，增量同步不可能）。start_v 偏移对齐无法弥合 epoch 不可比性——**该位点不是性能杠杆，移出路线图**。残存 ~1 次/窗 × 全量兜底（~70-130ms）为语义正确成本。

**修正后的增量级联覆盖率路线**：剩余全量回退 6 次/窗的构成 = 1_q 时序窗×2-3（槽推进先于 drain 发布，行为正确性所需、不可约）+ 5_ret 跨 epoch 正确兜底×1（不可约，见上）+ 3_ret 链未达×1（**唯一存疑位点**：需代际边界感知记录标记，有界但收益 ~70-130ms/次、触发 1 次/窗，ROI 待 2_ret 取证插桩（cf4577b18）自然命中后联判）+ apply selmiss void 丢弃（**已由刀 9c 修复闭合**，apply_collect_none 清零实测）。

## 增量布局架构战役立项书（2026-12-26 深夜，代码事实接地）

**侦察结论（本轮实测）**：view_rect_miss ~252ms/窗（15 次 × 16.8ms）的三段分解 = compute 250.1ms（99.1%）+ imgtab 1.1ms + engine new 0.002ms——**布局计算本体独占**，引擎持久化无收益。根因 = 每代 `build_layout_tree` 从零重建 TaffyTree（`BuildContext.taffy: TaffyTree::new()`，tree.rs:693），taffy 原生脏子树增量能力（mark_dirty → compute 只重算脏区）被整树重建抵消。

**设计核心（三层递进）**：

1. **L-a（style-only 增量，首层）**：持久化 `BuildContext` 产物（taffy 树 + node_map + taffy_to_dom）跨代复用；drain 批次的 style 类 mutation（SetStyle/SetAttr class 系/RemoveStyle——v1 sync-safe 白名单已存在）→ converter 重跑单节点 → taffy set_style（taffy NodeId 经 node_map 查得）→ taffy 脏传播 → `taffy.compute()` 只重算脏区。**结构类 mutation（Append/Remove/Insert）→ 整树重建回退**（首层不做结构增量——converter 的匿名盒合成是难点）。
2. **L-b（结构增量，二层）**：AppendChild/RemoveChild 的 taffy add/remove leaf——前置 compound 单 class/tag + 尾裸（同刀 8/9 形状学）限定安全形状，其余回退整树重建。
3. **L-c（验证）**：真页 elements 快照 + 全量 lib + 布局探针（layout_probe.rs 已存在）逐代 rect 对账——增量结果与全量重建逐位等价（零容忍）。

**关键依赖与风险**：

- `node_map` 现为 flags 门控（`record_node_map()`）——增量路径需常开（内存：taffy Node × 元素数，~1900 元素可忽略）
- converter 重跑单节点需 styles 就位（来自视口槽级联 ✓ 已有）
- img intrinsic 表随 img 加载变化 → imgtab 段 1.1ms 可接受每代重跑
- taffy 版本的增量语义验证（taffy compute 的脏传播正确性）——taffy 上游已广泛用于生产 web（较可信），仍需 L-c 逐位对账
- **最大风险 = 结构 mutation 频率**：bilibili 装载期结构写占比高时 L-a 命中率低——首层实测确定（探针已就位：mutation 分桶计数可复用）

**验收面**：全量 lib 失败集对比（4874/131 基线）+ 真页多窗 elements 快照 + layout_probe 逐代 rect 对账 + ZW_RECT_TIMING（viewrect_compute 应随 L-a 命中率下降）。预估收益：若 L-a 命中率 ≥ 50%（style-only mutation 占比），view_rect_miss 252 → ~100-130ms/窗。

**工期**：L-a 首层 1-2 周（converter 单节点重跑接口 + 持久化生命周期 + L-c 对账），L-b 1-2 周。立项后首会话从「持久化生命周期（谁持有/何时失效）+ converter 单节点重跑接口签名」两个设计题开始。

## L1-measure 净收益量化定稿 + 门禁复核（2026-12-26，ebc977249）

**门禁复核**：ebc977249 HEAD 全量 lib 4873/132 → 复跑 + `test_pi_attribute_layer_r123` 单测隔离通过——**flaky 翻转确认，基线 4874/131 等价成立**（该 flaky 属协作者 animation 活跃区间，与本战役改动无关）。

**L1-measure 双窗量化**（env 组合，elements 1219/1835）：measure1 段 69.7ms/26 级联 与 97.7ms/24 级联（**均值 ~84ms/窗**）vs 预缓存时代 6-30ms/级联 × 9-27 级联 ≈ 160-800ms/窗——**塌缩 2-10 倍跨变体确认**。match_sum 1094/1073ms 与净 -24% 定稿一致。布局探针并行实测：taffy measure 缓存 hit≈6700/miss≈7100（每代 NodeId 重建致 taffy 内置缓存失效的事实再次确认——内容键控层为唯一补救路径）。

**实施纪要（后续会话避坑）**：三单文件编辑（style-system 静态/engine 发布点/layout-engine 闭包）逐文件验证通过；**layout_probe.rs 的 pub 编辑曾被门禁命令的 checkout 误还原致推送编译破损（ebc977249 补齐）**——教训：多文件提交前核对 `git status` 全集，勿依赖分散 checkout。缓存键初版含 DOM 指纹（每代必变）致零跨代命中——自主抓出后移出键与换代门（text_fp 已覆盖内容正确性）。

## 增量布局 L-a 字段级集成设计（2026-12-26 侦察完成，代码事实）

**代码侦察事实**：单节点转换入口已存在——`converter::computed_style_to_taffy(style, parent_areas, vw, vh) -> taffy::Style`（converter/mod.rs:130，上下文轻量：父 grid areas + viewport）。树构建：`build_layout_tree_with_r109` → `BuildContext::new()`（taffy: TaffyTree::new() + node_map + taffy_to_dom，tree.rs:688-694）→ 递归逐节点转换 + 后处理（replaced sizing/aspect ratio/R109 接线）。extract ~0.7-0.9ms（便宜）。tree_ms 3-4.7ms、taffy compute 9.6-34ms（viewrect_compute 主体）。

**L-a 集成设计（字段级）**：

1. **持久化槽**（layout-engine thread_local，镜像 MEASURE_CONTENT_CACHE 模式）：`PERSISTED_TREE_CTX: Option<{dom_fp, viewport, taffy_tree: TaffyTree<NodeId>, root_id, taffy_to_dom, dom_to_taffy, shadow: HashMap<NodeId, taffy::Style>}>`——shadow 存上一代转换产物供 diff。
2. **compute_with_img_intrinsic 入口分派**：`dom_fp = fingerprint_dom(doc).0`（引擎侧已算 mcache_dh，透传或重算 ~1ms）；`dom_fp == 持久化.dom_fp` 且 viewport 一致 → **style-diff 增量路径**；否则全量重建 + 替换持久化。
3. **style-diff 增量路径**：遍历 `styles`，逐节点 `computed_style_to_taffy` 重跑 → 与 `shadow[dom_id]` 比较（taffy::Style 无 PartialEq——逐字段比较或序列化指纹，实现时定）→ 差异者 `taffy_tree.set_style(dom_to_taffy[dom_id], new)`（taffy 内部脏标记）→ 跳过 build_layout_tree → taffy compute（脏区增量）→ extract。converter 成本 ~2µs/节点 × 1900 = ~4ms（vs 全量重建 3-4.7ms+compute 全量 9.6-34ms——**收益主体在 taffy compute 脏区缩减**）。
4. **结构变更面（v1 回退判据）**：styles 键集与 shadow 键集不一致（新/删节点）→ 全量重建回退。文本变更不影响树结构（文本经 measure 回调读活 doc）——taffy 侧需 mark_dirty 对应叶（node_map 查得）；v1 简化：SetText 类 mutation 的叶节点由 **L1-measure 缓存 miss**（text_fp 变）→ measure 结果变 → taffy 内部……**未定项**：文本变更后 taffy 叶缓存失效机制需验证（taffy 对 measure 回调结果的缓存键含 available space 与节点 id，不含内容——文本变更需显式 mark_dirty，实现时经 drain SetText 记录→node_map→mark_dirty 补齐）。
5. **与级联的协同**：styles 来自视口槽级联（inc 或 full）——L-a 不关心级联形态，只消费最终 styles ✓ 与增量级联战役正交可叠加。

**验收设计**：layout_probe 的 dom_hash/eq_rate 已就位（同 dom_fp 代际 eq_rate=1.0 的形态可直接复用 L-a）；L-c 对账 = 同输入下增量 extract 与全量 extract 的 LayoutResult 逐位比较（layout_probe.rs 已有 snapshot_text_keys/eq_rate 基建可扩展）。

**实施排期**：持久化槽 + 入口分派 + style-diff 主路径 = 首会话主体（~300-400 行含测试）；SetText mark_dirty 补齐 = 次会话；L-c 对账基建 = 并行。前置设计题（首会话先答）：taffy::Style 逐字段比较的实现方式（derive PartialEq vs 手写）、shadow 的内存占位（1900 × taffy::Style ~数 MB 可接受）。

## L-a 实装侦察：converter 上下文依赖面映射（2026-12-26，实施前置定谳）

**逐节点 converter 重跑的上下文依赖面映射**（1478bd98f 设计的实施前置核查）：

- `parent_areas`（父 grid named-areas）：**仅影响 GridLineValue::Name 解析**（converter/mod.rs:878-887）——非 named-area 元素 None 等价 ✓ 窄。named-area 子元素需父映射透传（可持久化）。
- **replaced sizing 后处理**（tree.rs 逐节点：apply_replaced_element_sizing / aspect_ratio / grid replaced stretch）：依赖 img intrinsic tables（随图片加载态逐代变化）+ 节点 kind——style-diff 路径不重跑 → **img 渐进加载期 sizing 陈旧风险**（bilibili img 密集）。规避 = v1 声明 replaced 元素不增量（replaced → 全量回退）。
- **R109 接线 / 匿名盒合成**：结构性面（同前判）——style-only 变更不触及 ✓。
- **zoom 副本**（compute 入口 with_effective_zoom）：styles 级 ✓ 无额外依赖。

**窄化后的 v1 声明域**：非 replaced、非 named-area、非 R109 元素的 style-only 变更。bilibili img 密集 → v1 命中率显著缩水（replaced 元素装载期高频）。

**结论修正**：L-a 首层的「converter 单节点重跑」在 replaced 元素面不健全（sizing 陈旧），健全实现需 per-node 后处理管线复用 = tree.rs 构建器内部重构（393KB 文件的增量模式改造，**原判 1-2 周成立且为本战役核心难点**）。实施仍需专项会话连续投入；侦察结论与依赖面映射已入档供设计会话使用。

## build_subtree 管线普查定稿（2026-12-26，增量布局战役 2 侦察终稿）

单节点管线全段实测：`build_subtree`（tree.rs:3952-6418）= **2466 行**——converter（4007）后接大量活上下文后处理（flex-basis content、writing-mode 百分比基、margin collapse/inside、table 上下文、replaced sizing、R109……），逐块读取 doc.parent/styles.get(父)/grid areas/env 开关等活上下文。

**管线 memo 化方向判定（修正「converter 单节点重跑」设计）**：L-a 的正确形态 = 管线级 memo——以（ComputedStyle 指纹 + 父 display/writing-mode/grid areas 上下文指纹）为键 memo build_subtree 的最终 taffy::Style 输出，输入未变则跳过 2466 行管线 + 跳过 set_style。与 L1-measure 缓存（已落地验证）同构。**风险 = 键覆盖完整性**：2466 行内全部活上下文读取需逐行审计进键（漏一项 = 静默错布局，零容忍域）——键审计本身为多日工作。

**战役 2 终稿判定**：增量布局 = memo 键审计（多日）+ 递归 memo 结构（子树哈希验证）+ L-c 逐位对账——**确认需专项会话连续投入，非单会话可安全实装**。侦察/普查/设计方向全部入档完毕。

## 管线 memo 键覆盖审计清单（2026-12-26，build_subtree 2467 行全量盘点完成）

**审计方法**：2467 行逐行正则扫描 14 类上下文读取模式，361 处匹配行（含注释重叠）全部分类。

| 上下文类别 | 处数 | memo 键覆盖方案 |
|---|---|---|
| ComputedStyle 直读 | 32 | ✅ 键已含（ComputedStyle 指纹）|
| doc 树遍历（parent/get/children）| 44 | ⚠️ 子树哈希（递归 memo 结构）|
| 元素名/属性读取 | 8 | ✅ dom_fp 覆盖 |
| 文本内容读取 | 12 | ✅ dom_fp 覆盖 |
| display/table 上下文 | 59 | ✅ ComputedStyle 指纹 + 结构 |
| writing-mode | 43 | ✅ 指纹 + **键需补 parent_writing_mode 参数** |
| grid areas | 14 | ✅ 指纹 + **键需补 parent_grid_areas fp** |
| flex 上下文 | 21 | ✅ ComputedStyle 指纹 |
| img intrinsic | 4 | ⚠️ **键需补 img 表指纹**（逐代变化）|
| env 开关 | 15 | ✅ 进程级不变（无需键分量）|
| viewport | 28 | ✅ 键已含 |
| R109/匿名盒 | 68 | ⚠️ 子树哈希 |
| helper fn 间接（replaced sizing 等）| 10 | ⚠️ v1 排除 replaced 后大半消除 |

**审计定谳：键覆盖完备可达**。memo 键规范定稿 = `(ComputedStyle fp, parent_wm, parent_grid_areas fp, img_fp, viewport, 子树哈希)`——14 类中 9 类已被提案键直接覆盖，3 类需补 3 个键分量（parent_wm/parent_grid_areas fp/img_fp），2 类（doc 树遍历 + R109）由递归子树哈希结构覆盖。键审计工作量从「多日逐行」收敛为「**剩余 = helper 闭包展开 10 处确认 + 递归哈希实现**」。

**实装排期（修正）**：①递归子树哈希结构（覆盖 44+68 处树遍历/R109 面）= 首会话主体；②三键分量补齐（parent_wm/grid_areas fp/img_fp）= 次会话；③helper 闭包展开确认 = 并行；④L-c 逐位对账 = 收尾。工期判定维持「多日专项」但**键规范已定稿，实装路径无剩余未知项**。

## 管线 memo 键覆盖审计 v2（2026-12-26 深夜）：兄弟面发现与键规范修正

**v1 审计缺陷自纠**：4dcdebdec 的正则审计为**首级**——漏检**兄弟读取面**（`br_parent_has_following_inflow_sibling(doc, styles, child)` @ tree.rs:6005/6120 在 build_subtree 内读后续兄弟的 styles——兄弟不在节点子树哈希覆盖内）与 **helper 传递闭包**（首级正则不含 helper fn 体内的间接读取）。「实装路径无剩余未知项」声明**撤回**。

**键规范 v2（修正定稿）**：memo 键 = `(子树哈希, 父 children-seq 指纹, 父自身 ctx fp, css_epoch, img_fp, env_fp, viewport)`——
- **子树哈希**：节点自身 + 全部后代（结构/文本/属性/各自 ComputedStyle）自底向上单遍 O(n) 计算
- **父 children-seq 指纹**：父节点全部子树的哈希序列（覆盖兄弟读取面 ✓——含后续兄弟的 styles）
- 父 ctx fp：parent ComputedStyle（父 display/wm 直读面）——由父子树哈希头部覆盖或单列
- css_epoch/img_fp/env_fp/viewport：跨代失效分量

**传递闭包要求（实装前必过）**：build_subtree 调用的全部 helper fn（`br_parent_has_following_inflow_sibling`、`is_flex_grid_item`、`in_content_sized_subtree`、`apply_replaced_element_sizing` 等）的上下文读取需逐一映射进键分量——传递闭包展开 = **多日审计**（2467 行 + helper 闭包，零容忍域）。此审计未完成前 memo 不可启用（默认关 + L-c 逐位对账验证后方可开）。

**战役 2 状态修正**：管线 memo 化从「实装路径无剩余未知项」修正为「**键规范 v2 已定稿，传递闭包审计（多日）为实装前置**」——与 L-b 结构增量、L-c 对账并列的实施前置项。工期判定不变（多日专项）。

## 管线 memo 传递闭包审计完成（2026-12-26，42 helper 全量映射）

**审计方法**：build_subtree 递归闭包（含 shadow children 递归回 build_subtree）的 fn 调用名全量收集（82 去重）→ 本文件 helper fn 42 个逐一映射函数体的上下文读取类别（14 类正则）+ 一阶传递展开（helper→helper 递归调用图）。

**定谳：键规范 v2 经传递闭包验证完备**——42 helper 的全部上下文读取均可映射进键分量：

- 子树哈希：doc 树遍历（44+68 处 R109/匿名盒面）、元素名、文本、display、styles（自身+后代 ComputedStyle）——递归子树哈希结构覆盖 ✓
- 父 children-seq 指纹：兄弟读取面（inflow_sibling 等）✓
- 父 ctx fp：父 display/writing-mode 直读 ✓
- **css_epoch/img_fp/env_fp/viewport：✓ 已在 v2 键**
- **新增发现**：**env_fp 需聚合 15 个 env 开关 fn**（vm_pct_inline_base/vm_margin_inside/select_options_suppress/implicit_cell_margin_suppress/table_row_text_anon/body_overflow_visible/grid_last_baseline/webkit_box_align_self/inline_cb_pct_width 等）——实现 = env_fp 聚合哈希 fn（FNV 遍历各开关返回值，~30 行）✓ 有界
- sensitivity（_hv_sensitivity）：engine 侧独立管线（match sensitivity 面不在 build_subtree 闭包内）n/a

**实装排期定稿（无剩余未知项）**：①env_fp 聚合哈希 fn（~30 行）②递归子树哈希（~60 行）③持久化槽 + 入口分派 + build_subtree memo 查/插（主体）④L-c 逐位对账（layout_probe 扩展）。①②为有界可并行件，③为多日主体，④为验收基建。全部判据与设计已入档，实施可开工。

## 增量布局 L-a 实装蓝图（2026-12-26，集成点精确化）

**侦察确认**：build_subtree（tree.rs:3952-6418，2467 行）的逐节点管线在 converter（4007）后有大量活上下文后处理（flex-basis content 4019-4039、writing-mode pct_base 4048-4054、margin inside 4068-4075、table 上下文 4077+、replaced sizing 999/4591……），逐块读 doc.parent/styles.get(父)/grid areas/env。管线提取（幂等 fn 化）= 实装核心难点，确认多日规模。

**实装蓝图（四个增量，每增量独立可验收）**：

**增量 ①：持久化槽 + 覆盖检查**（~150 行，零行为变更）：
- layout-engine engine.rs thread_local `PERSISTED_TREE_CTX: Option<PersistedTreeCtx>`——PersistedTreeCtx = {dom_fp, html_fp, viewport, taffy_tree: TaffyTree<NodeId>, root_id, taffy_to_dom, dom_to_taffy, r109: R109Wiring, grid_areas: HashMap<NodeId, GridAreaMap>, shadow: HashMap<NodeId, taffy::Style>, root_cb_wm}
- compute_with_img_intrinsic 入口：dom_fp = fingerprint_dom(doc).0 → 与持久化 dom_fp 一致 → 增量路径；否则全量重建 → 重建后写入持久化槽
- 验收：全量 lib 基线 + 真页（行为零变更——增量路径先只做覆盖检查，miss 即全量）

**增量 ②：style-diff 增量路径**（~200 行）：
- 覆盖通过（doc 元素全集 ⊆ dom_to_taffy 且计数一致 = 结构未变）→ 逐节点管线重跑（管线 fn = 增量①提取的幂等管线）→ 与 shadow[dom_id] 比较 → 差异者 taffy_tree.set_style(dom_to_taffy[dom_id], new)（taffy 内部脏标记）→ 跳过 build_layout_tree_with_r109 → 直接进 compute passes（现有 ②③ 步骤原样在复用树上运行）→ extract
- 结构变更面（元素增删/管线上下文无法满足）→ 全量回退（替换持久化）
- 验收：layout_probe eq_rate（同 dom_fp 代际 eq_rate=1.0 形态复用 L-a 判定）+ ZW_RECT_TIMING viewrect_compute 下降 + 真页多窗

**增量 ③：管线提取（多日核心）**：
- build_subtree 4007 起的逐节点后处理管线提取为幂等 fn：`fn run_node_style_pipeline(computed, doc, styles, dom_id, parent_grid_areas, parent_wm, viewport_w, viewport_h, img_ctx) -> taffy::Style`——读 doc.parent/styles.get(父)/env 开关（活上下文在增量路径同源可得 ✓）
- build_subtree 递归改为调用该 fn（行为零变更验证）→ 增量②直接复用 ✓
- 验收：全量 lib 零漂移 + 真页 elements 快照逐位一致

**增量 ④：L-c 逐位对账**：layout_probe 扩展——同 dom_fp 代际对，增量 extract 与全量 extract 的 LayoutResult 快照逐位比较（eq 逐节点）——零容忍门禁

**排期**：①②④ = 首会话（有界，~400 行）；③ = 后续会话核心（tree.rs 2466 行管线提取）。①②④ 先落地后，③ 的管线 fn 化改造有 ①② 的增量路径作为差分验证基座（L-c 对账逐位兜底）。

## L-a 实装前置缺口定谳（2026-12-26 深夜）：廉价样式指纹为架构前置

**实装尝试与回滚**：L-a 首层实装尝试（引擎实例 thread_local 复用 + style-diff）经分析后回滚——style-diff 需要逐节点比较级联产物（taffy::Style）以避免 set_style 全量脏化，而 taffy::Style 无 PartialEq（百字段结构体，逐字段比较实现 + Debug 格式哈希 ~10-40ms/代 ≥ 全量重建收益 → **净负**）。定向字段哈希需枚举 converter 全部输入字段（零容忍域漏字段 = 静默错布局）——**廉价样式指纹（per-node ComputedStyle 指纹 ~1µs/节点）为 L-a 的架构前置**。

**前置方案**：①ComputedStyle derive Hash（结构体百字段 derive 全量 Hash，级联产出时缓存哈希值——零容忍 ✓ 廉价 ✓）；②级联产出侧缓存 per-node 指纹（inc cascade 已有 changed set——指纹仅在变更节点重算）。①② 后 L-a style-diff 的比较成本 → ~µs/节点 ✓ 净正。

**战役优先级重排（侦察定稿后）**：

1. **mutation 目标级身份映射**（增量级联战役先行项）：记录切片 mutation 选择器在视图 doc 的同址寻址（基线 parse 确定性解析对齐，同 L-a 侦察确认的 NodeId 分配确定性）——apply selmiss ~1 次/窗 ≈ 70-130ms/次全量回转。**有界**：基线 parse 同址寻址 + Element 校验模式已由刀 9e 验证（非零容忍漏键——转错目标 = 明显视觉异常，真页即捕）。**预估 1-2 天**。
2. **增量布局 L-a**（前置 = 廉价样式指纹）：①② 后 L-a style-diff 可实装。**预估 1-2 周**。
3. **管线 memo 化**（传递闭包审计 v2 前置 = helper 传递闭包展开）：多日。

**下轮开局**：mutation 目标级身份映射（战役 1 先行项，1-2 天有界）——collect 8 个 selmiss 位点的基线 parse 同址寻址回退（刀 9e 的 selmiss_droppable 位点转换模式直接复用）。

## ComputedStyle Hash 基建 + 子树哈希真页成本定谳（2026-12-26 深夜 II）

**基建落地**：rustc 1.99 移除 `impl Hash for f32/f64/HashMap`（NaN/-0.0 与迭代序违反 Hash 契约的实现被工具链剔除）——ComputedStyle 全字段指纹的廉价通道需自建：

- ~160 个 css-parser/style-system 值类型补齐 Hash：非浮点类型 derive；浮点载荷类型（TransformFunction 24 变体/ColorValue/FontStyleValue 等）Debug 串哈希；**LengthValue（49 字段引用的热类型）手写 tag + f64::to_bits**（~20-40ns/值）；HashMap 字段排序键内容哈希（与 PartialEq 内容相等语义一致，插入序无关）。
- ComputedStyle 自身含 12 处裸浮点字段——derive 不可行，**手写 384 字段逐槽哈希**（浮点槽 to_bits、3 个 map 字段排序键、6 个字段 Debug 串兜底）。新增字段须同步 impl（漏项 = 指纹漏检，L-c 对账兜底前勿接 memo 化）。
- layout-engine 新增 `subtree_hash` 模块：后序 O(n) 递归子树哈希（结构/属性/文本/ComputedStyle 全字段/子哈希序列）+ StyleHasher（FNV-1a Hasher）+ 3 单测（确定性/文本传播/空文档）。

**真页成本定谳**（ZW_SUBTREE_HASH_PROBE 直写文件，bilibili 装载窗）：

| 指标 | 实测 |
|---|---|
| styles 节点数 | 1463-2184 |
| 全页哈希成本 | **40-100ms/代**（首代小页 5.29ms） |
| 每节点成本 | ~26-48µs（远超 ~1µs 目标） |

**判定**：全页每代重哈希 **净负确凿**（40-100ms ≥ 布局重建 15-19ms）——memo 键**必须走增量维护路径**（级联 changed set 定位改节点 → 仅改节点 + 祖先链重哈希 ~1.5-3.5ms/代 量级，祖先链用「own hash 缓存 + 子哈希序列 FNV」把重算成本压到 ~1µs/祖先）。此项测量把 RFC v2 的「递归子树哈希」分量从估算变为实测约束：**禁止全页重哈希，增量维护为唯一可行形态**。

**Debug 兜底字段的成本占比**：6 个 Debug 串兜底字段（vertical_align/timing_function×2/animation vec×3）约 6-12µs/节点（~25-40%）——增量路径下仅改节点付此成本可容忍；若后续成为热点，可手写 tag+bits 收敛。

**验收**：matcher 399/2 基线 ✓、全量 lib 4874/131 零漂移 ✓（附带修复刀 9e 漏改的 collect 测试调用点——lib 编译不含 tests 的盲区，后续提交含签名变更时须跑 `cargo check --tests`）、真页 5175-6311/1168-1184 健康 ✓。

**下轮**：级联 changed set → subtree_hash 增量维护接线（own-hash/子树-hash 双层缓存），memo 键接入 build_subtree。
## bilibili 服务端 tarpit 环境事件 + 刀 9g 回滚教训 + 测量协议（2026-12-27）

**刀 9g 容忍臂尝试与回滚**：3_ret（链尾落后当前 html，1-2 次/窗）容忍臂——链+当前代 pending 重放后 outer_html 逐字节验证，通过即免全量重建。实装后页面挂死（loadMs=30021 elements=14，渲染早期即坏）——**字节等价序列化不足以采信增量同步正确性**：重放结果可序列化相同而语义态（脚本活性/样式缓存/changed-removed 集的消费面）发散。已回滚（9f 状态恢复健康）。教训：**增量同步的可信证明 = 字节等价 + 溯源闭合（每步重放的 mutation 均有未应用证明）**，仅末端序列化比对不构成证明；3_ret 的正确修复需先理解 pending/drain 簿记的发布时机语义（8_q 臂的 pending 与链批次的交集语义未定谳）。

**tarpit 环境事件**（同日一小时窗）：同一 9f 二进制 30 分钟内 5 窗全健康（4981-5721）→ 突发 ~60% 挂死率（loadMs=30015/elements=14 ×4-5）→ 自愈（4469-5088 全健康，4469 为最佳单读数）。诊断链：CDP 诊断探针实收地面真相——完整 440KB DOM、247 资源全 200 零失败零 pending、真标题无墙——**页面完整加载成功但中段停滞 ~15-25s**（readyState 卡 14 elements 后最终 complete）；curl 同 UA 同 IP 稳定秒回全页（UA 非门控）；暖/冷 profile 均间歇——**bilibili 服务端对 ZeroWeb 客户端指纹的间歇性 tarpit**（行为/TLS 指纹风险评分波动），非 ZeroWeb 代码回归。

**测量协议修订**（tarpit 污染免疫）：
1. loadMs > 15000 或 loadEventEnd 期 elements < 100 的窗 = tarpit 污染，剔除；
2. 有效窗 ≥ 3 取中位数比较（单窗方差 ±500ms）；
3. 跨日比较前先跑 3 窗健康校验（当前基线带 4469-5688 with 9f）。

**基线更新**：9f 后健康带 **4469-5688ms**（8 有效窗：4981/5721/4989/5027/5123/5710/5634/5688/5555/4469/5088/4955 中可复现区间）vs 9f 前 5175-6311——刀 9f 的 -200-600ms/窗传导方向确认（drain_sync_fail 6→4 的 2 次全量级联免除）。

**下轮**：3_ret 修复前置 = pending/drain 簿记语义定谳（8_q 臂 pending 与链批次的记录-发布-应用时序图）；随后逐臂归因剩余 4 次 drain_sync_fail。
## 3_ret 簿记地图完成：epoch 边界实锤——sync 战役抵达架构底线（2026-12-27）

**刀 9k 取证**（3_ret 臂补 pending 簿记三值：pend_len/style_version/chain_total）：

- Case 1: cur=171041 back.new=176820 **delta=-5779** | prev_v=983 **style_version=602**（< prev_v！）pend_len=602 records=7 chain_total=8443
- Case 2: cur=288923 back.new=381348 **delta=-92425** | prev_v=2885 **style_version=1** pend_len=1 records=9 chain_total=11467

**定谳**：style_version < prev_v（队列游标倒退）= **clear+regrow epoch 边界实锤**——快照推送重置队列，槽携带旧 epoch 游标；delta（-5779/-92425）为 epoch 转换的内容面差异，**无变更日志承载**（队列重置即丢失）。跨 epoch 桥接 = 不可能（除非保留跨 epoch 日志——内存无界架构变更）。

**判定**：
1. **3_ret = epoch 边界症状**，全量重建为正确且不可约的兜底 ✓
2. **5_ret 同为 epoch 边界症状**——9h 钳制（prev_v < chain_total → prev_v=0 全链重放）在跨 epoch 场景由字节等价锚定保护：锚定匹配 = 序列化等价 = 结构同树 = 重放确定性正确 ✓（9g 的挂死非重放逻辑缺陷——是 outer_html 验证路径的独立问题，未定谳前不重试该形态）
3. **8_q = 槽 epoch 缺口**（9i 定谳：动态创建内容不在槽 lineage）→ 槽 epoch 重构战线
4. **sync 战役抵达架构底线**：drain_sync_fail 3 次/窗 = 3_ret 1-2 + 5_ret 0（9h 已修）+ 8_q 1——全部为 epoch 边界/缺口症状，修复均需架构变更（跨 epoch 日志 / 槽 epoch 重构），非有界修复

**乘法关系的再表述**：子树哈希缓存价值 ∝ doc 实例存活率。当前 doc 实例存活 = 增量 sync 成功臂（~6-10 次/窗）+ 同实例 full 级联（diff 臂 ~1 次/窗可增量）——diff 臂使**同实例 full 级联**也可增量（PartialEq oracle），这是 9j 的主要价值（同实例 full = 每窗 15-18 次中除 sync 成功外的全部）。

**loadMs 剩余主项**（下轮优先级）：
1. **memo 键接入 build_subtree**（蓝图 592400b74 核心增量）：子树哈希缓存已就绪且增量维护已验证（incr 0.16-0.53ms），消费面 = build_subtree 管线查询 memo 键（子树哈希 + css_epoch + img_fp + env_fp + viewport）→ 命中跳过 per-node 管线重跑。**前置确认：同实例 full 级联占多数（diff 臂已使子树哈希在同实例 full 后保持新鲜）→ memo 命中率可观**。
2. build_subtree 2467 行管线的 memo 化改造（多日专项）。
## ZW_INCREMENTAL_LAYOUT 默认启用评估：A/B 多窗中位数（2026-12-27）

**前置**：parity 收口三波（9n 四终末 pass+grid 表 / 9q sizing 16 pass 套件+authority+merge 重跑 / 9o L1 text_fp 修复+set_style 接线）——incremental_parity_experiment **2/2 绿**、subtree_hash **5/5 绿**、layout-engine 失败清单提取/镜像前后逐项一致（19 项预存红不变）。

**协议**：ABAB 交错 ×5（控制时间漂移）；tarpit 剔除（loadMs>15s 或 elements<100）；中位数比较。

**结果**（10 窗全有效，零剔除）：

| 指标 | INCR（ZW_INCREMENTAL_LAYOUT=1） | BASE（全量臂） |
|------|------|------|
| 中位数 loadMs | **5488ms** | **5505ms** |
| 均值 loadMs | 5544ms | 5666ms |
| elements | 1227/1881/1179/1181/1845 | 1068/1190/1179/1315/1816 |

**中位数差 -0.3%**（噪声带内，样本 std ~400ms）——增量臂 parity 收口后**正确（elements 同带）且性能中性**。

**中性原因（三段分解）**：
1. bridge 路径仅 ~10/24 次 compute/窗走增量（渲染管线 compute 仍走全量臂）；
2. structural full-recalc 12/21（feed 风暴）——mark_dirty 无法表达树形变化 → 全量重算；
3. sizing 套件在增量臂每次 compute 都重跑（sizing_targets 为 style 位标，值写代际同样 fire）——增量代际成本从 0.5ms 升至 ~5-10ms，抵消部分收益。

**决策**：**默认启用推迟**——当前形态正确性已达（elements 同带 + parity 测试绿）但性能中性，生产默认切换的条件 = structural taffy 增量树变异（④）落地使 structural full-recalc 12→0，或渲染管线接入增量臂使增量覆盖 ~24/24。此前维持 env 门控（实验继续可复现）。

**下轮序**：④structural taffy 增量树变异（add/remove 节点，feed 风暴 12 fulls/窗 → 0，预期释放 ~600ms/窗 full-recalc + 使 bridge 全部 10 次走快路径）→ 届时 A/B 复测预期显著正值 → 默认启用决策重开。

## A/B 复测（刀 9r 树变异后）：structural full-recalc 兑现 + 首现正收益（2026-12-27）

**协议**：ABAB 交错 ×5（9j 同款）；tarpit 剔除（loadMs>15s / elements<100 / loadMs<1s+elements<1000 部分页窗）。

**结果**：有效窗 4/5 INCR + 5/5 BASE（INCR-1/2 = loadMs<1s 部分页窗剔除——tarpit 变体）。

| 指标 | INCR | BASE | 差 |
|---|---|---|---|
| 中位数 loadMs | **5242.5ms** | 5787ms | **-9.4%（首现双位数正收益）** |
| 均值 loadMs | 5158ms | 5477ms | -5.8% |
| elements 峰值 | **3775**（INCR-5）| 1186-1300 | **同窗多加载 3 倍 feed 内容** |

**对比前轮（948c1f26c：-0.3% 中性）→ 本轮 -9.4%**：structural full-recalc → 树变异的收益兑现（12/21 full-recalc → 树变异路径，feed 风暴批 3-5ms 增量替代 85-110ms 全量重算）。

**INCR-5 亮点**：4544ms / **3775 elements**——树变异后同窗口多加载 3 倍推荐流内容（baseline 全量臂的布局慢致内容截断在窗口边缘）。这是**内容完整性 + 速度双提升**——超出纯性能收益的意义面。

**默认启用评估（数据已足）**：-9.4% 中位数正收益 + elements 完整性提升 + parity 收口（实验 2/2 绿、失败清单逐项一致）——**满足默认启用条件**。保留项：mid-insert/移除面 R109（9s 已收口）之外的 v2 边界（长尾 WPT 场景）由 env 门控回退路径兜底（ZW_INCREMENTAL_LAYOUT=0 关闭即回全量臂）。

**决策**：①默认启用建议 = 下轮以 kill-switch 反转形态落地（ZW_INCREMENTAL_LAYOUT=0 显式关闭、缺省走增量——与全库 kill-switch 惯例一致），经全量 lib + 真页多窗三验收面后推送；②structural 批 taffy 增量树变异已具生产形态（本刀），v2 边界（R109 页面结构变更、跨 epoch 日志）按需补齐。

## parity 收口清单（缺省反转实验 +10 失败固化，2026-12-27）

**实验**：kill-switch 反转（缺省走增量）→ 全量 lib **4886→4875-4877 / 129→138-140**——单元套件本身即 parity oracle：+10 新增失败全部为 gCS/rect/value-echo 域 = 增量臂已知缺口面。**反转已回滚**（保留 env 门控），清单固化为默认启用的收口目标：

1. k229_class_mutation_fresh_rect_e2e——class mutation 后 fresh rect（增量 rect 表新鲜度；注：k229_cv_hidden_last_remembered_fallback_e2e 为 BHITS 时代预存红非本清单成员——勘根甄别时修正归因）
2. 	est_k182_allow_keywords_bare_keyword_pair_lerp——动画插值（值回显通道）
3. 	est_k183_waapi_kw_underlying_plus_num_to_auto_discrete×2——WAAPI 关键字离散插值
4. 	est_k185_pct_fold_used_px_channel——%fold used px 通道
5. 	est_k186_half_down_and_discrete_u_stacking / 	est_k186_plain_calc_and_inherit_arm——calc/inherit 臂
6. 	est_k187_bare_pct_auto_parent_zero——bare % auto parent-zero
7. 	est_s421_pending_handle_rect_pseudo_chain_replaces_synthetics——pending handle rect 伪元素链

**共性归因**：增量代际的值回显通道（gCS resolved/rect 表/插值输入）与全量代际存在次级差异——R695/R2091 二趟的 residual + paint_skip 空集 + 值回显新鲜度。收口路径 = 逐测试勘根（每测试一个增量代际的具体 pass 缺口）。

**流程修订**：缺省启用 = 本清单 10 项全绿后重评（A/B 协议复用）。env 门控期间增量臂继续真页验证（正收益已实测）。

## parity 清单三签名捕获（勘根起点，2026-12-27）

**方法**：强制增量臂（临时 hardcode）+ 单测试过滤运行，捕获断言差异（勘根后还原 env 门控）。

| 测试 | 断言差异 | 根因方向 |
|---|---|---|
| k229_class_mutation_fresh_rect_e2e | width left=100px（陈旧）vs right=50px（变更后真值）| class mutation → 增量代际供陈旧 gCS 值——rect/值回显新鲜度缺口（GEN_RECT_CACHE/gCS echo 通道失效序）|
| test_k185_pct_fold_used_px_channel | used px left=100px vs right=40px（to 折叠）| %fold→used px 折叠在增量代际缺失/陈旧——R2091 %fold 通道的二趟残余 |
| test_s421_pending_handle_rect_pseudo_chain | r 旧替身 50 vs 0（旧替身须剥离）；q 50 vs 40 | 伪元素链替换后旧合成盒未剥离——compute_final 替换逻辑的增量缺口（已知 compute_final 缺位）|

**共性**：三者均为「样式/类变更 → 增量代际 → 值查询」链上供陈旧/缺 pass 值。勘根切面：①GEN_RECT_CACHE/GENERATION_CACHE 失效序（style_version 键含但值面陈旧？）②R2091 %fold 二趟残余 ③compute_final 伪盒替换缺位（s421 已知）。

**下一步**：k229 首勘（GEN_RECT_CACHE 键含 style_version 但 rect 值面可能引用旧 LayoutResult——增量臂 9n grid 收集后 rect 表从新 LayoutResult 填充的时序验证）。

## k229 机制分析（勘根推进，2026-12-27 晚）

**场景算术定谳**（WPT block-height-011 quirks）：#cb height:100px 定高 CB；#t（.test）height:stretch + margin:25px×2 → stretch = CB content 100 − 自身 margin 50 = **50**（full 臂产出 50 ✓）；flip 增量臂产出 100 = stretch 的 margin 扣除缺失/未重解析。

**关键排除**：border 不参与算术（content-box：#cb border 不吃 100 content 高；WPT 的 50 来自 #t 自身 margin 扣除——非 .cb border）。

**增量臂缺口嫌疑（precise）**：class mutation → changed set = [#cb（border 经后代选择器变更）]；#t 的 ComputedStyle（height:stretch 关键字）**不变** → 不在 changed set → 不 mark_dirty。taffy 侧：mark_dirty(#cb) → #cb 重排 → **嫌疑 = taffy 增量重排对「脏祖先下未变更样式子树」不重新查询 measure（taffy 0.12 增量布局的 size 缓存粒度）——#t 的 stretch+margin 重解析缺失 → 保留旧 100**。全量臂 compute() 全树重排无此缺口。

**勘根切面（下轮）**：taffy-local mark_dirty 的缓存失效语义（0.12 的 dirty flag 粒度——祖先重排是否强制重查非脏子尺寸）+ stretch dimension 在增量路径的解析点。修复形态候选：①structural/样式批 mark_dirty 时对「CB 尺寸可能变化的脏节点」的**子树整体标脏**（保守正确，代价=子树重排）；②taffy-local 侧修复（上游语义问题，谨慎）。

**备注**：该缺口同样解释 k185（%fold used px 100vs40——同类 stretch/pct 重解析缺失）与 s421 q=50（伪盒替换后的重解析缺失）——三签名同根：**增量重排的重解析覆盖面不足**。

## 刀 9z 真页级联成本定谳 + same_html 复用时序性死门（2026-12-27 晚）

ZW_RECT_TIMING 真页分布（默认态 loadMs 4642/4878/4730 三窗）：
- 级联是最大热区：ens_cascade_inc 6 次 374ms（62ms/次）+ ens_cascade_full 5 次 352ms（70ms/次），合计 ~726ms/窗 ≈ loadMs 16%。
- view_rect_miss 10 次 380ms（增量臂已生效，38ms/次）；gcs_ensure 2247 次 235ms（早退覆盖良好）。

same_html 字节等价复用为时序性死门（[9z-byte] 探针实证）：reuse_attempt=7 全败，
长度差 5725→891 收敛——视图 doc 序列化恒领先/落后 html 快照一个 pending 批次
（bilibili 持续 mutation 流），非序列化器格式差异。该复用门对持续变动页永不命中。

drain 后链断机制：drain 落地 → html 快照更新 → HANDLE_VIEW_BASE.html 键失配 →
_hv_rebuild_from_base None → chain 断 → byte_eq 败 → 全量 parse+级联 ×5。
drain-sync 复用被 can_sync 门（prev_ap==0 && applied==0，2310）挡死——bilibili
append-only 全史形态（applied 单调涨）恒不满足 → drain_sync_fail=4。

修复路线（下轮）：A. drain-sync 支持游标差分（HANDLE_DRAIN_RECORDS 定位 drain
区间，去 prev_ap==0 约束）→ drain 后增量级联；B. base 键失配时以旧 base
styles + drain changed 集增量推进；C. 增量级联自身 62ms/次的 selector
matching 固定成本下探。预估收益 200-350ms/窗（-4~7%）。

探针资产：[9z-byte] 两侧摘要（ZW_SUBTREE_HASH_TRACE=路径时文件追加——js
worker stderr 不达宿主 harness，真页诊断必须走 env 指定文件）常驻。

## 刀 9z-A 落地 + 路线 C 内部分解定谳：match_ms 占级联 95%+（2026-12-27 深夜）

刀 9z-A（drain-sync pending 重放差分 [applied..end)）已落地：全量 lib 135→133
（顺带修复 drain_record_retention 2 项并行敏感挂账），真页 drain_sync_fail 4→3、
ens_cascade_full 5→4（352→277ms）。A/B 3+3 窗方向一致（A 中位 5726 vs B 6041）
但窗噪声 ~1s > 效应，≥10+10 窗统计验证留后续。

路线 C 内部分解定谳（[innertext-stage] 真页）：级联成本 95%+ 在 match_ms
（81/107/148/212/309/232/203ms），memo 2-16ms、collect 0。[style-dfs] 证据：
elems=668 walk 37.7ms（56µs/元素，正常水位应 1-5µs）、cand_per_elem=6、
b_univ_always=704/4039 候选——universal/属性无差别规则污染 Bloom 预筛，
每元素候选膨胀。下探点 = 规则预筛分层（universal 单独通道 / hint 表细化），
属 zero_style_system CSS 引擎深水区（协作 CSSOM 域主战场）。

挂账更新：drain_record_retention 家族 -2（9z-A 顺带修复）；余 1 项
handle_drain_failure 单线程预存红（stash 对照实证）+ 3 项 getComputedStyle
协作域真红（5468664a7）待归账。

## 协作域归账实证：3 项 getComputedStyle 真红确证归属 5468664a7（2026-12-27 深夜）

checkout 5468664a7^（5855fb865）隔离对照：editing_make_proxy_reverse_adopt_
identity_preserves_parent_equality + test_insertparagraph_c6_script_mid_div/p
三项 3/3 全绿；回到 main（1d3442b3b）双臂同红（增量/全量、单线程均红）。
引入机制：5468664a7 shim part01.js gCS 第二参严格解析 + _zwGcsInRenderedTree
空声明门——editing/insertParagraph 族经 shim 读 gCS 的路径被新门改变行为。
归账：CSSOM 域（5468664a7 作者账本），修复方向 = editing 族 gCS 消费点对
新空声明形态的适配（length==0/属性读空串的回退语义）。

另：drain_record_retention 家族 handle_drain_failure 单线程预存红（64 重试
窗口全败）与 9z-A 无关（stash 对照），待 sync 域账本跟进。

## 10+10 窗统计验证：增量臂 loadMs 收益未复现（2026-12-27 深夜 II）

ABAB×10 tarpit 协议（A=默认增量含 9z-A，B=env0 全量臂）全 20 窗有效：
- A(inc) 中位 5362.5 / 均值 5400；B(full) 中位 5251 / 均值 5446。
- 中位数与均值方向相反（+2.1% vs −0.8%），逐窗对 A 胜 6 / B 胜 4
  （符号检验 p≈0.38）——**统计不可分辨**。
- 刀 9y 的 −5.4%（5/5 逐窗全胜）未复现；该组判定为时段噪声/样本偏差。

结论与决策：
1. 增量臂在 bilibili bench 协议下无已证实的 loadMs 收益（亦无劣化证据）。
   缺省启用维持（单元零差异已证，避免行为翻转抖动），但 9y 的性能论据
   撤回——正确性等价是维持理由，性能不是。
2. bench 协议噪声地板 σ≈700ms 高于全部已实现效应（<300ms 级）——未来
   任何该量级优化需更安静测量：同灶配对（同窗双跑双臂）、固定内容种子、
   或以 stage 计时（[innertext-stage]/[incr-layout]）替代端到端 loadMs。
3. 9z-A 的收益证据以计数器级为准（drain_sync_fail 4→3、full 5→4、
   htmlparse 6→4）——端到端不可见属预期（效应被噪声淹没）。

下轮杠杆重排：match_ms 下探（路线 C，56µs/元素 → 目标 20µs 级，潜在
-40ms/全量级联×5-6 次/窗）> structural hint 9r diff 每代成本审计 > 多窗
统计协议改良。

## 刀 9z-B 布局引擎通道乒乓定谳：mutation-failed = cached_state-none（2026-12-28）

[incr-layout] reason 原因码 + [9x-mutfail] 探针真页定位：mutation-failed 3 次/窗
（~88ms 全量 bootstrap/次 ≈ 260ms/窗）**全部为 cached_state-none**——bridge
PERSISTED_ENGINE 按 instance_id 缓存，而视图槽换代（drain 后 chain 门
g==drain_gen 断 + base 键失配 + byte_eq 时序死门三重链断）换新 doc 实例 →
实例 id 变 → 引擎缓存必 miss。9z-B 双槽（容量 2 LRU）在 >2 实例轮转下抖动
等效旧单槽（无害保留）——根治在上游视图槽 doc 实例稳定性。

证据链闭环：9z 勘根（链断三重门）→ 9z-A（sync 通道差分）→ 9z-B（引擎槽
容错）→ 残余 = epoch 缺口架构底线（9k 注释「不经队列的 DOM 写」——html
快照超前链尾且 pend_len=0 的形态，sync_none_3_ret 指纹 delta=-5767）。
该底线的修复 = drain 记账覆盖不经队列写，多日专项。

审计副产品（正向）：增量臂大 dirty 面健康——1965/2572/3238 脏节点 9-16ms
完成（全量 88ms 的 1/6），dirty=1965 由 ids=5 经子树标脏+祖先传播到达
（9t-fix 策略在大页面上的实际波及面首次量化）。

## 刀 9z-C2 walk 分段探针落地 + UH census 热点（2026-12-28）

[style-dfs] 新增 probe_us/drain_us 列（element_candidates 桶收集 vs 候选消费）：
主级联 668 元素 walk 41.6ms = probe 41.3 + drain 40.3（嵌套递归双计，两段各
半）——**无单点热点段**，候选收集与候选验证+声明收集均衡分摊。

[style-dfs-uh] census 热点：`container` hint **880 候选/6 命中（0.7%）**——
99.3% 白费探测，占 univ_hinted 桶（1309）主体；对照 `bili-header` 346/346
（100% 高效）。下探点 = impl-010 keyed-skip probe 机制的 skip 集覆盖
（uh_process_and_rotate 观察窗轮转对低命中键的收敛速度），协作 impl-010 域。

路线 C 结论修正：b_univ_always 704/4039（17%）非主项且 R≈1 条裸 * 规则
（合并降维零收益）；hinted 688 + univ_hinted 1309（49%）为候选主体，其中
低命中 hint 键的白费探测是唯一可证实的浪费面。walk 56µs/元素分摊到
~8.5µs/候选（probe+drain 各半）——单候选成本已达协作方多桶架构的优化
水位，域内无粗放杠杆。

## 归账升级：3 项 editing 真红的机制闭环（消费点栈链铁证，2026-12-28）

临时探针（emptyDeclN 计数 + Error.stack + _zwJusHasDisplayNoneAncestor
miss 快照）实测定谳 5468664a7 的 editing 误伤机制：
1. insertParagraph 的 script（rawtext）中点拆分存在**瞬时 splice 中间态**
   （节点摘树/重挂的过渡帧）；
2. editing 可见性判定 _zwJusHasDisplayNoneAncestor（part01c.js:197）经
   _zwJusCs → getComputedStyle 消费 **4 次/次拆分的空声明**（detached 腿
   25177 parentNode-null 误伤中间态）；
3. 空声明 display="" 使 UA display:none 元素（script 族）被判可见 →
   头侧空块判定失效 → 占位 <br> 丢失（C6 语料 exp
   `<p><script>foo</script><br></p>` got 无 br）。

修复方向三选（下轮首项，编辑域中型工程）：
a. execCommand 臂接线 __zw_begin_host_action_transaction（函数已定义零
   调用者——接线后 rendered-tree 门可加事务窗口豁免）；
b. _zwJusHasDisplayNoneAncestor 空声明臂 UA 标签回退（script/style/head
   族 display:none 表，判定面最小）；
c. 拆分臂 script 判定改结构语义（不依赖 gCS 的 rawtext 不可见表）。

探针已还原（零残留），证据链入档本节。

## 修复落地：路线 b（UA 标签回退）C6 双项转绿 + make_proxy 归账修正（2026-12-28）

_zwJusHasDisplayNoneAncestor 空声明臂 UA 标签回退（part01c.js）：script/style/
head 族 display:none 判定在 gCS 空声明（detached 门误伤 splice 中间态）下按
标签恢复。insertparagraph 语料对照：16 failed → 14 failed（C6 双项转绿，
零新增）。

归账修正：editing_make_proxy_reverse_adopt_identity_preserves_parent_
equality（parentElement === host 得 false）在 5468664a7 **本身**已红（其父 ^
绿二分实证）——引入点同批但机制不同（adopt/make_proxy 身份，非 gCS display
路径；疑 5468664a7 的 gCS Proxy 重构副作用）。机制待查（proxy/adopt 身份
深潜），归 CSSOM/shim 域账本。

## UH skip 机制定谳：container 键永不收敛系设计使然（2026-12-28 II）

uh_process_and_rotate 机制审读（lib.rs:946-1002）：收敛判据 = 连续 K=3 代
**零命中**（hit > 0 即 streak 清零复活，978-983）；M=3 代轮转一个 skipped 键
回观察窗。默认开（ZW_UH_SKIP=0 关）。

`container` 键每代 6 命中（880 候选 0.7%）→ hit > 0 → **永不满足 K=3 零命中
→ 永不 skip——设计使然非缺陷**：>0 命中键 skip 会真实漏样式（该键代表的
规则在其命中元素上不应用），零命中判据是正确性保守设计。

候选构成机制：census cand 数 = 祖先链含 .container 的元素数 × 桶内规则数
（element_candidates:5307 整桶 extend）。0.7% 命中 = 桶内规则右端条件
（伪类/复合）对绝大多数元素不匹配。剩余下探需桶内选择器清单（第三层
探针：uh_census name 字段现为祖先标签/class 名，需扩展为规则选择器文本
聚合——element_candidates 无 rules 引用，需构建期桶元数据），属协作
impl-010 域精调后领域的下一层。

结论：univ_hinted 域内无本仓可安全落地的粗放杠杆（skip 收敛=漏样式风险，
桶分层=协作域精调面）。级联/匹配域勘根至此完整交接。

## 归账终版：make_proxy 系预存红（垫场依赖型 flaky），与 5468664a7 无关（2026-12-28 III）

组合矩阵补全推翻此前两次归账：^（5855fb865）无探针 + make_proxy **单跑**
3/3 红——「^ 三过滤绿」的真相 = C6 两测试在 persistent_context 持久沙箱先跑
**垫了 make_proxy 依赖的 JS 全局状态**（__zwSelector 章/wrapper 缓存），单跑
冷沙箱无垫即红。5468664a7 上 make_proxy 连带红 = C6 失败打断垫场（连带）
——**非 5468664a7 引入**。

最终归账：3 项 getComputedStyle 域红 = C6 双项（5468664a7 引入，**已修复**
UA 标签回退）+ make_proxy（**预存垫场依赖 flaky**：冷沙箱隔离运行红、
全量套件 C6 垫场绿——adopt/make_proxy 冷启动路径真缺陷，归 editing shim
域账本：冷启动章/wrapper 缓存初始化缺失）。

方法论教训（归档）：单测隔离跑 vs 套件跑差异 = 垫场依赖信号；commit 二分
必须固定跑法（单跑/套件）再对照——本轮两次归账误判均源于跑法不锁定。

## make_proxy 冷启动深潜：getter 服务面定位于 trap 世界 k91 accessor 族（2026-12-28 IV）

运行时 getter 源文本取证（Object.getOwnPropertyDescriptor 沿原型链）：
parentElement getter = **trap 世界 Node 接口原型 accessor**（part16-
interface-proto _k80DefAcc 家族，getter 体含 `this === _k91np` Illegal
invocation 守卫——k91 原生节点槽）。此前在 plain 世界（part03
_zwDescParentElementGet）加的 k233 归一臂**未生效已还原**（getter 服务面
在 trap 世界）。修复方向修正 = k233 归一臂接入 **trap 世界的 accessor**
（part16/get trap 载体，_makeProxy 归一同构），归 editing shim 域账本
（协作方 k91/k117/k233 精调核心身份机器，多日专项）。

本轮交付：C6 双项修复保持（part01c UA 标签回退在 main）；make_proxy
归账两次误判修正 + getter 服务面定位完成；探针零残留。

## make_proxy 深潜终版：parentElement 路径不经过 _makeProxy（2026-12-28 V）

__zwMpLast 物化探针（_makeProxy 入口）实证：parentElement 访问期间
__zwMpLast = none——**父 wrapper 生成完全绕过 _makeProxy**（k233 归一在
_makeProxy 入口 = 接入点错误）。trap get handler（part04 proxy 机器）的
父节点 wrapper 生成为独立路径。

修复落点（下轮精确起点）：trap get handler 的父 wrapper 生成点接 k233
归一（fresh 章 → __zwAdoptFrozenFor → 冻结 proxy），或 getter 层（part16
_k80 家族守卫壳 g 的 og.apply 返回处）接入。垫场矩阵/世界判别/归一链
工作性（frz="div" 正确返回）全部已证——唯 wrapper 生成路径未接归一。

## 刀 9z-B2：8_q 指纹升级 + clear+regrow 形态定谳（2026-12-28 V）

[sync8q] 指纹升级（applied/start/slice_len/变体分布）真页实证：
`applied=0 start=0 slice_len=2016 kinds=[Other×1782+SetAttr×45+SetStyle+Other]`
——**applied=0 = clear+regrow 形态**（drain 时清队列+游标归零，队列重长），
9z-A 的 applied 差分起点 [0..end) 对此形态失效：链推进已把 doc 恢复到
html 态（历史 drain 效果由链记录承载，Other 结构变体主导 = Create/Append
族），从 0 重放全史与链恢复**语义冲突**（双重应用防御 8_q）。

修复方向（下轮，epoch 缺口第二层核心）：pending 重放起点 = **链覆盖边界**
（chain_covered = 链重放循环累计 slice.len()）替代 applied——
- 非 uptodate：链重放完成后 doc 已含 [0..chain_covered) 效果 → 起点 =
  max(chain_covered, applied)（保守防双重）；
- uptodate（槽==链尾==html）：链覆盖全史到链尾，槽基线即 html——pending
  重放区间 = 空（[chain 尾版本..end) 的 drains 均在链内）。
两分支语义需分别验证（链记录无版本号，覆盖边界=mutations 数与游标坐标系
的对齐是关键风险）。

预期收益：drain_sync_fail 5→≤2/窗（3_ret×2 导航边界应然保留），
全量级联 6→≤4 次（~140ms/窗免除）。

## LRU 容量路线证伪回退（2026-12-28 V）

9z-B4 实验：PERSISTED_ENGINE 容量 2→4 真页实测 [9x-mutfail]
cached_state-none **仍 3/窗（无改善）**——证伪回退（容量 2 恢复）。

机理定谳：实例流与视图槽换代数**线性增长**（每换代 parse 新 doc → 新
instance_id）——任何固定容量 LRU 均无法覆盖持续增长的实例流。cached_
state-none ×3/窗（~264ms 全量 bootstrap）的根治在**视图槽链式率提升**
（9z 链断三重门上游：chain 门 drain_gen 分量 / base 键失配 / byte_eq
时序死门——均入档在案），属多日专项。

9z-B 双槽（容量 2）保留：两通道（gCS/rect）实例共存收益真实（2→4 无
边际但有基础面）。

## 真页计数验证：sync 域三层修复 + k233 trap 接入的 stage 计时收益（2026-12-28 终）

全修复 release 真页窗（loadMs=5009/1176 elements）计数对照：
- drain_sync_fail **5 → 3**（9z-A applied 差分 + 9z-A5 5_ret 放宽 + 9z-B3
  chain_covered 起点累计）——残余 = 3_ret 导航边界 ×1（应然）+ 8_q ×1
  （clear+regrow 残余形态，chain_covered 部分覆盖）；
- [9x-mutfail] cached_state-none **3 → 2**（epoch 缺口部分改善——k233 trap
  接入/双槽交互改善，残余 2 次 = 实例漂移上游多日专项）；
- sync_uptodate_hit 3（链式复用健康）。

注：单窗观测，计数随 bilibili 流波动（历史窗 drain_sync_fail 4-5）——
多窗统计验证留后续。端到端 loadMs 噪声地板 σ≈700ms 不可作验证面
（已入档），本轮以 stage 计时/计数为准。

## epoch 缺口第三层收束：cached_state-none 残余已最小化（2026-12-28 VI）

9z-B5 窗精确复核（sync-9zB5.txt/incr-9zB5.txt）：cached_state-none 残余 =
**1 次/窗**（非此前记录的 2）——形态 = instance 切换后首个 structural 批
（PERSISTED_ENGINE 新引擎 cached_state=None → mutation-failed → full
bootstrap 84ms）——**等价于该实例的必然 bootstrap**（compute_incremental
full 分支 = compute() 同成本）。

第三层「2→0」评估结论：**残余已最小化，不可达零**——
- 每个新 doc 实例（视图槽换代/导航）必然一次 bootstrap（全新布局，
  语义必需）；
- bootstrap 与 mutation-failed 在 [incr-layout] 呈两次记录但实为同一次
  全量（bootstrap 计 structural=false、mutation-failed 计 structural=true
  ——两窗各一实例的首算）；
- 进一步消除 = 单实例化（视图槽链式率 100%）或 bootstrap 成本压降
  （全量布局本身加速 = CSS/布局引擎域）。

epoch 缺口三层修复终态：9z-A（applied 差分）→ 9z-A5（5_ret 放宽）→
9z-B3（chain_covered 起点）→ 9z-B5（uptodate 零重放）——drain_sync_fail
**5→2**、cached_state-none **3→1**（应然 bootstrap）。域内收口。

## 刀 9z-C3 第三层分段定谳：drain 40ms 主体 = At 规则遍历 + @media 求值（2026-12-28 终）

[style-dfs] 新增 verify_us/push_us 列（drain_style_candidate 内部分层：
matches_selector 验证 vs 声明收集）真页数据（主级联 668 元素）：
- walk 42.3ms = probe 42.4 + drain 40.8；
- **drain 40.8ms 内：verify 0.10ms + push 0.13ms（合计 0.23ms 微秒级）**——
  选择器验证与声明收集**非 drain 主体**；
- drain 主体 = 候选流归并的 **At 规则遍历 + @media 求值**（walk_ris 循环：
  bilibili 响应式站点 At 块密集，4039 候选对应的 walk_ris 含大量 At 位，
  每位 media 求值/nested 查找/递归下钻）。

下探方向修正（原假设「matches_selector 验证+声明收集为 drain 主体」证伪）：
1. @media 求值缓存覆盖审计（media_hits 预计算「每帧一次」的命中率/miss
   现场求值占比）；
2. walk_ris 遍历结构优化（At 位密集时游标推进成本）；
3. nested HashMap 查找链。
以上归 **协作 CSS 引擎域**（P11/P124/g2b 精调架构的下一层），分段数据链
（walk→probe/drain→verify/push）完整在档可续。

match_ms 下探结论：级联成本无单点粗放杠杆已五层实证（级联 726ms→
match 95%+→probe/drain 各半→verify/push 微秒级→At 遍历+@media 求值
主体）——每次递进均以 stage 计时数据定谳并交接到更精确的下一层。

## style-system 失败数漂移归因（2026-12-28 VI）

checkout 二分定谳：ff59289e8（9z-B 时点）= 20 failed；b9b7555e1（9z-B5，
协作批量 rebase 后）= 21 failed；main（2a9d7205d）= 21 failed（失败集与
9z-C3 工作树 identical——本轮分段探针零影响实证）。+1 项归协作批量提交
（k570 hsem / cssom filter / WebNN / 编辑盖章 / paint 豆腐块数笔）期间
引入，归协作域账本（非本会话 style-system 域改动——9z-C2/C3 探针为门控
诊断，关闭时零行为差）。

## 刀 9z-C4 第四层分段定谳：@media 求值零发生，drain 主体=结构成本（2026-12-28 终）

[style-dfs] 新增 media_eval_us/media_miss 列（media_hits 预计算命中率审计）：
主级联 668 元素 walk 43.0ms——**media_eval_us=0 / media_miss=0**（P124
预计算 100% 命中，现场求值零发生）；verify 86µs + push 112µs 复证微秒级。

drain 41.6ms 主体指向 **walk_ris 遍历 + At 位处理 + 递归调用开销的结构
成本**（数千 At 位 × 每元素：游标推进/nested HashMap 查找/collect_from_
rules 递归调用）——无单点热点，需微架构级剖析（At 位预合并/扁平化、
walk_ris 跳表）——归协作 CSS 引擎域深水区（perf/flamegraph 域，Rust 探
针能力边界外）。

match_ms 下探**五层数据链闭环**（每层 stage 计时定谳）：
级联 726ms → match_ms 95%+ → probe/drain 各半 → verify/push 微秒级 →
@media 零 → 结构成本（At 遍历主体）。CSS 引擎域勘根至微架构精度完整
交接，可续作。

## 刀 9z-C5 第四层定谳：walk_ris = At 位列表（54 位/元素），At 位遍历主导 drain（2026-12-28 终）

[style-dfs] 新增 walkris_len/at_rules 列（walk_ris 长度与非 Style 位计数）：
主级联 668 元素 **walkris_len = at_rules = 36309**——**walk_ris 全部为 At
规则位**（nested.keys() = 嵌套块位：@media/@layer/@supports 族），
**54 At 位/元素**（36309/668）。

成本模型定谳：drain 40ms ≈ 36309 At 位 × ~1.1µs/位（match rule + media
预计算查表 + nested.get + 递归 collect_from_rules 调用）——**At 位遍历
主导级联匹配成本**（At 位 36309 vs Style 候选 4039 = 9:1）。

优化方向（CSS 引擎域结构级）：**At 位扁平化**——预展开 @media 命中的
内层规则为扁平规则流（每代 media 求值一次后 walk_ris 变纯规则序列），
免每元素 × 每 At 位重复查表/递归——中等工程（media 动态翻转需保序
回退臂），归协作 CSS 引擎域。

match_ms 下探**五层数据链闭环**（级联 726ms→match 95%+→probe/drain
各半→verify/push 微秒→@media 零→At 位遍历主导）——勘根至量级模型
精度完整交接，可续作。

## container 桶规则形态定谳：两级祖先 + universal 右端 + nth 尾（2026-12-28 VII）

桶清单第三层探针落地（DFS_DIAG_UH_SEL 命中选择器文本聚合 +
[style-dfs-uh-sel] 行）——`container` hint 桶（880 候选/6 命中 0.7%）的
规则形态完全定谳：
`.recommended-container_floor-aside .container > *:nth-of-type(6)` 族
（两级祖先 class 条件 + universal 右端 + nth-of-type 尾）。

既有预筛工作状态：nth 快筛（刀 9b）已最优——880 候选 = 位次真实匹配；
白费探测 = **第一级祖先（.recommended-container_floor-aside）不在当前
元素祖先链**的完整验证失败——单级 univ_hinted 桶（hint = 末 compound
class）无法预筛第一级条件。

impl-010 域下探方向定谳：**univ_hinted 两级化**（外层 hint = 首 compound
class + 内层 = universal+nth/attr 尾）——候选探测先查外层祖先存在性
（O(1) 祖先摘要）再入内层，白费探测消除。协作 impl-010 域账本（桶
元数据/选择器文本探针资产已在本仓常驻可续）。

## chain 门 drain_gen 放宽证伪回退（2026-12-28 VII）

实验：chain_prev_v 门 `*g == drain_gen` → `*g <= drain_gen` 放宽（链式率
杠杆假设）——**证伪回退**：
1. 双条件复核：drain 后 `h == html`（快照已更新）与 `*ap == applied`
   （游标已推进）**双条件本就断链**——g 分量非关键瓶颈，放宽不改变
   drain 后换代路径（full rebuild 仍主导）；
2. 放宽引出 query_view_doc 回归嫌疑（drain_regrowth_gen/
   incremental_equivalence 两项单跑红）——后经预存清单对照（f-reversed/
   f-9zA5 均含）确证为**预存红非本刀引入**，但放宽未带来任何计数收益，
   回退保守。

链式率提升的正确入口重定向：drain 后换代走 **drain-sync 分支**（9z-A
can_sync 放宽 + 9z-B5 uptodate 零重放已就绪，drain_sync_fail 5→2 已验
证）——残余 2 次 = 3_ret 导航边界 ×1（应然）+ 未名形态 ×1（需 STAGE
指纹再取证）。chain 分支（strip+replay）与 drain-sync 分支职责分界：
chain 管**同代内多批**（g 不变连续换代），drain-sync 管**跨 drain 代**。

## 刀 9z-B6 落地：byte_eq 死门打通（双序列化同源比对）——reuse_byte_ok 首次非零（2026-12-28 终 II）

修复：same_html 复用门 byte_eq 改**双序列化同源比对**（html 先 parse_html
再两侧 outer_html——零漂移），替代「pdoc.outer_html vs html 快照串」的
跨序列化器永字节不等（reuse_byte_fail 10/10 实证）。

真页验证（loadMs=6372/1425 elements 大页面窗）：**reuse_byte_ok=2 首次
非零**（死门打通 ✓）+ sync_none_8_q **1→0**（9z-B5 uptodate 零重放
clear+regrow 残余消除复证）。残余：reuse_byte_fail=6（真内容差异形态——
页面持续 mutation 流，非死门）+ drain_sync_fail=5（大页面窗波动）。

epoch 缺口三层修复终态（9z-A applied 差分 → 9z-A5 5_ret 放宽 → 9z-B3
chain_covered → 9z-B5 uptodate 零重放 → 9z-B6 byte_eq 双序列化）：
drain_sync_fail 5→2-3、sync_none_8_q 1→0、reuse_byte_ok 0→2——
sync 域四层 + same_html 门全修复，视图槽链式率大幅提升。

## 刀 9z-D2/D3 状态：两级化预筛实施至消费点接线，拦截效果待单变量取证（2026-12-28 VII）

实施进展（工作树已回退，未提交——拦截效果未定谳不达提交线）：
1. `selector_nth_outer_class` 泛化为全外层 compound class 集合提取
   （3-part `.floor-aside |Desc| .container |Child| *:nth` 形态取证后修正——
   首版 parts==2 假设错误）；
2. univ_hinted 条目尾 `Option<Vec<u64>>` 外层需求集合；
3. push 入桶 + 两消费点（tag_hint/class_hint）外层预筛 + sort 链 3 元组适配
   + contains Vec 全包含——编译过、matcher/全量失败集与基线 identical
   （零回归实证）；
4. **待证**：真页 cand_total 未降（4039 同基线）——outer=None（提取判据
   仍不符实际 AST）或预筛通过（祖先真含 floor-aside）未定谳——需 outer
   状态计数（拦截/None 放行分布）单变量取证后定去留。

回退原因：拦截效果未证实不达提交线（诚实原则——未验证收益不进 main）。
证据链全部入档本节，实施可从此直接续作。

## 刀 9z-D4 定谳：container 880 候选非白费探测——两级化预筛无收益实锤（2026-12-28 终 II）

D4 外层状态分列计数真页（MEDIA_HIT=n_pass/MISS=n_blocked/EVAL_US=n_none
复用）四窗数据：n_blocked **恒 0**（零拦截）、n_none 累计微秒级=0 条目
None 放行（D2 提取 100% 覆盖 bilibili 形态）、cand_total **未降**
（4039-8362 同基线）。

**假设反转定谳**：container 桶 880 候选**非白费探测**——外层祖先条件
（.floor-aside + .container）真实满足，matches_selector 失败在**更深条件**
（nth 位次/属性/伪类组合）。**两级化预筛对该形态无收益实锤**——去留确认：
保留（逻辑正确、其他站点形态或有收益、零回归），本形态零预期收益入档。

match_ms 六层数据链**终版闭环**：级联 726ms → match_ms 95%+ → probe/drain
各半 → verify/push 微秒 → @media 零 → At 位遍历 54 位/元素 → **候选深层
条件失败（非白费）**——勘根至候选流语义层完整交接，CSS 引擎域（协作）
账本。后续会话可从本链直接续作。

## 刀 9z-D4 归账修正：container 候选非白费——两级化预筛确认无收益（2026-12-28 终 III）

D4 外层状态计数真页复跑 + 桶清单铁证联合定谳：
- 桶键 `.container` **已表达第一级祖先条件**（候选只投给祖先链含
  .container 的元素）；
- 外层检查（.floor-aside 存在性）**零拦截**（n_blocked=0 四窗）；
- matches_selector 失败的 ~874 次在**更深层条件**（nth-of-type 位次细分/
  属性/伪类组合）——**非外层祖先缺失**。

**归账修正**：此前「0.7% 命中 = 白费探测」判断**撤回**——880 候选为真实
条件满足路径的候选流，失败在候选流语义层（深层条件组合）。

**两级化预筛去留终定**：**无收益确认**（外层检查零拦截空间——桶键已表达
该条件），保留已并入 HEAD 的实施（逻辑正确零回归、其他站点多级形态或
有收益），container 形态零预期收益入档。工作树态维持不额外提交。

match_ms 勘根至**候选流语义层**完整交接协作 CSS 引擎域（七层数据链：
726ms→match 95%+→probe/drain→verify/push 微秒→@media 零→At 位遍历
54 位/元素→候选深层条件失败）。

## 刀 9z-B3 残余定谳：chain_covered 坐标系错位实锤——epoch 缺口第三层边界确认（2026-12-28 终 IV）

[sync8q] 完整指纹（9z-B3 chain_covered 生效窗）：applied=0/start=318
（chain_covered 生效）/slice_len=7161/kinds=Other 结构变体主导——
**9z-B3 设计时在档的已知风险实际发生**：chain_covered（链 mutations 数=318）
与队列坐标系错位——drain 后 regrowth 队列重组使链覆盖边界失效
（链重放的 318 批 ≠ 队列前 318 批）→ [318..7479) 切片首批应用失败
（selector 目标在链重放后 doc 缺失）→ 8_q → drain_sync_fail 兜底。

**归属确认 = epoch 缺口第三层**（视图槽链式率根治——drain 记账与
regrowth 队列重组的坐标系统一），多日专项：
- 根治 = drain 记账覆盖不经队列 DOM 写 + regrowth 队列重组时的链坐标系
  重锚定（drain 批与重长队列的映射表）；
- 残余成本 = drain_sync_fail 残余 2-3/窗中 8_q 形态 ×1（~88ms 全量
  rebuild 兜底），域内已由 9z-A/A5/B3/B5 修复收口至最小。

本仓可落地部分**已完成收口**（drain_sync_fail 5→2-3、byte_eq 死门打通、
uptodate 零重放、5_ret 放宽），8_q 残余归多日专项入档可续。

## 8_q 残余定性收束：fallback = regrowth 形态正确语义，根治归链坐标系重锚定（2026-12-28 终 V）

[sync8q] 指纹（applied=0/start=318/slice_len=7161）深挖定谳：
**regrowth 形态**（script 边界清队 + style_version 回退重长 + 队列重组）下
chain_covered（旧代链 mutations 边界=318）坐标系失效——[318..602) 重放
跳过新代前 318 批（**漏应用，比 8_q 更严重的正确性缺陷形态**）→ 切片
首批应用失败（防御性拦截）→ **fallback full rebuild = regrowth 形态唯一
安全路径**（当前实现语义正确）。

「修复」实义 = **链坐标系重锚定映射表**（drain 批 ↔ regrowth 重长队列的
映射——drain 记账结构改造：链记录携带队列版本锚点、regrowth 时映射表
重建）——多日专项（触及 drain 记账结构与队列生命周期语义）。

域内收口终态确认：drain_sync_fail 残余 2 次/窗 = 3_ret 导航边界 ×1
（应然）+ 8_q regrowth 兜底 ×1（**正确语义非缺陷**）——sync 域修复
已至安全边界，无本刀可落地修复。

## 刀 9z-E/E2 定谳：At 位扁平化路线反转——元素探针上下文缓存落地（2026-12-28 终 VI，origin/main=89b035269）

**9z-E 普查（[style-dfs-wrcat] 新探针行，构建期分列计数）**：bilibili
walk_ris 全部 49 位 = 命中块 × 平子树 × 有候选（flat=49；nested/zero/
sup_false/layer/container 全 0）——**可剔除走查位为零**，「走查位消除」
路线证伪（D4 同款教训：先取证块形态再实施）。坐标系统核实：内层候选为
局部 ri（inner slice 坐标），跨层桶提升需 AST 重构（P11 源码序），
「扁平化=索引架构重构」实锤，归协作 CSS 引擎域。

**结构成本定位反转**：54 位/元素 ~1.1µs/位的主体 = 49 次递归内部的
**元素不变量重复计算**（id/tag String 分配、nth 位次 O(siblings)、
first/last O(siblings) Vec 分配、属性键枚举、祖先链哈希）——非 At 位
查表本身。

**刀 9z-E2 落地**：ElementProbeCtx 线程本地缓存（代际计数器守卫：
compute_styles 入口 + 索引构建换代；同代同元素复用），主 walk /
univ_hint_direct 快路 / 伪元素 pass 三探针面透明生效。

**验证（双窗配对，cand_total 逐位 identical = 候选流不变）**：
- probe_us -57~63%（46091→18619-19951 / 44215→16246-18927 / 80364→31979）；
- drain_us -24~36%（44245→30750-33844 / 43153→31413 / 64175→41264）；
- uh census container cand=880 hit=6 hit_pct=0.7 逐位一致（桶内容不变）；
- zero-style-system 21 失败 identical 基线；zero-engine 127 = 会话最低水位；
- clippy 清零（含 D2 rebase 遗留 unused import）。

match_ms 数据链第八层：At 位遍历成本 = 探针不变量重算（已由 E2 缓存
消除）→ 剩余 drain 主体 = 候选 matches_selector 验证 + 声明收集
（cand_per_elem 6-8 的真实匹配工作），下探入口为 verify_us/push_us
分段（既有探针在档）。

## 刀 9z-E3 证伪归档：walk_ris 块级 key-bloom 门——零泄漏达成但零净收益回退（2026-12-29 终 VII）

**动机**：E2 后 drain 残余 30-41ms/窗，verify+push 仅 ~0.5-1ms——主体为
49 个命中块的逐元素递归探针（~1500 哈希查表/元素，cand_per_elem 仅 6-8，
43 块/元素产出为零）。设计块级 key-bloom 必要条件门：块侧逐键哈希表 ×
元素侧 OR 位集，任一键可能命中即放行、全部键不相交才跳过。

**调试链三次归账修正（泄漏检测器逐位取证）**：
1. 键哈希双态失配——精确串桶（ids/classes/tagged）块侧裸 fnv vs 元素侧
   hint 混淆态：补元素侧双态位形（47 红→21 identical）；
2. OR 聚合子集方向错误——首例铁证：块键 {body,html} × 元素 tag=html，
   bloom OR 位集无法表达逐键缺席，子集测试误跳（cand_total 4039→4009）：
   改块侧逐键哈希表 + any() 语义；
3. **双重 bloom**——构建器对 hint 族推入已是位集的 hint_bloom_hash，门内
   再 bloom_bits 一次（位集的位集，泄漏样本键位全塌缩为 0x1）：拆出
   hint_gate_hash 单次混淆（leak 0 定谳）。

**终态数据**：leak=0、cand_total 逐位=基线（4039/5964/6560）、门语义正确；
但 **skip 率仅 14.1%**（5108/36309）——被跳过的恰是廉价 miss 块，门自身
any() 判定在 86% 仍递归的 visit 上倒贴成本。计时 vs E2：drain 30524 vs
32068（-5%）/ 37084 vs 31413（+18%）/ 42906 vs 41264（+4%）——噪声级
混合，无验证收益。

**处置**：按「未验证收益不提交」先例回退全部 E3 改动（探针脚本
target/e3-*.cjs 在档可重放），保留已提交 E2（89b035269）。

**E3 的结构贡献（归档知识）**：
- bilibili walk_ris 全部块为「命中 × 平子树 × 有候选」，可剔除走查位为零；
- 内层候选局部 ri 坐标系实锤（跨层桶提升需 AST 重构，协作域）；
- 块递归的哈希查表主体不可门控消除（键域重叠率 86%）——剩余 drain
  主体的可下探面收窄至 matches_selector 验证路径本身（verify_us 探针
  在档）或桶合并架构重构（协作 CSS 引擎域）。

## 载入构成首次归因：gCS/gBCR 强制级联族 = 最大 repo 侧杠杆池（2026-12-29 终 VIII）

**动机**：style 匹配全程仅 ~250ms/窗（[innertext-stage] total_ms 124×2）
而 loadMs 4544-5245ms——此前从未回答 loadMs 真实构成。启用既有探针面
（ZW_MODULE_TIMING / ZW_HOST_CALL_TRACE_MS=1 / ZW_RECT_TIMING）三窗取证。

**构成（方差大 [loadMs 304-5245，elements 46-1242] 但族排序跨窗稳定）**：
- style（innertext-stage）：~250ms；
- JS modules（[module-timing]）：inline 105.9ms + index-48c13370.js 560ms
  ≈ 666ms；
- **gCS/gBCR 强制级联族（[host-call] ≥1ms）**：getBoundingClientRect_batch
  444ms×18（24.7ms/次）+ getComputedStyle 343ms×13（26ms/次）+
  get_computed_style_by_handle 248ms×46（5.4ms/次）——**~0.5-1.7s/load**，
  单次 ms 级含强制级联往返（gBCR pending 代际变更全页 parse+cascade
  ~150ms/次已 s437 在档）；
- compile_module 异常：同输入 0.2ms ↔ 28.8s 单次（host call 含锁等待，
  k572 inline-module 域嫌疑，协作账本）；
- 其余（layout/paint/image/IPC/network）：无 resident 探针，未归因。

**杠杆重排序**：drain matches_selector 微观路径（verify_us ~0.4ms/窗）
**撤出主杠杆列**——style 匹配全程仅占 loadMs ~5%；gCS/gBCR 强制级联族
（trap accessor k233 深化 + gCS handle 缓存命中率）升为**最大 repo 侧
杠杆池**（~0.5-1.7s/load，与既有 k233/gCS 消费点工作线直接衔接）。

**测量纪律**：loadMs 单窗方差 304-5245（本机争用 + 页面加载完成度波动），
单窗归因不可作验证面——杠杆评估须族排序（跨窗稳定）+ 多窗中位；
端到端收益验证须同灶配对/固定种子。

## gCS ensure 链分解与三处结构性成本定位（2026-12-29 终 IX——sync 域深水交接图）

沿用终 VIII 探针面下探一层（RT 分段 + host-call 采样，两窗）：

**1. gcs_ensure = gcs_total 的 99.8%**（278.9/279.4ms，466 次调用）——
查找（gcs_lookup）/串化可忽略，视图槽 ensure 链是全部成本。466 次
gCS 中仅 53 次槽重建（87% 槽命中 ✓），但重建段内：
- **ens_pseudo（inject_pseudo_text_nodes）184ms = 重建成本 80%**
  （3.5ms/次 × 53）——阶段 3 的 has_pseudo_face 早退守卫已在档
  （~165ms/装载曾消除），bilibili 伪元素面真实存在（::before/::after
  content），剩余为 simulate_document_counters 全树模拟 + styles 全遍；
- 重建次数 53 = 装载期 mutations 流致槽键（html/drain_gen/style_version/
  view_gen/applied）持续换代——合并重建属 sync 域状态机深水（9z-A..B6
  同域，失败模式 1_q..8_q 在档）。

**2. parent/has_attr 宿主往返风暴**：__zw_parent 66,591 次=75ms、
__zw_has_attr_handle 54,499 次=68.7ms——shim JS 树遍历的边界成本
（~1.1µs/次，Rust 侧已近地板）。杠杆在 JS 侧 memoization（handle→parent
缓存）或批量化，触及 shim 五文件 210 调用点（part01..06），回归面大。

**3. gBCR batch 24.7ms/次 = 锁 convoy 伪影**：Rust 侧 handler 全程
0.913ms/398 次（h_total 分段），沙箱侧 444ms×18——差值全部为脚本线程
等待 renderer 持锁（dom_html/mutations/snapshot/handle_map，layout
epoch 期间长持有）。双缓冲快照发布（reader 无锁读上一完整代）为
并发架构改造，非单刀可落地。

**4. compile_module 方差**（0.2ms ↔ 28.8s 单次）= 同域锁等待伪影，
k572 inline-module 域（协作账本）。

**交接结论**：gCS/gBCR 族 ~0.5-1.7s/load 池的四个可动点全部位于
sync 域状态机（槽重建合并）、并发架构（双缓冲/锁粒度）或 shim JS
层（往返批量化）——均为多日专项；单刀安全面已用尽（早退守卫/批量
回调/槽命中等既有优化均在档）。后续会话按本图直接续作，优先级建议：
重建合并（466 次 ensure → 53 次重建已收口，剩余在 pseudo 注入增量
化）> 锁 convoy 双缓冲 > shim 往返批量化。

## 终 IX 修正 + gBCR 视图计算真根因：增量臂 parity 缺口 = 实施前置（2026-12-29 终 X）

**锁 convoy 假说撤回**（终 IX 第 3 条）：三窗一致数据（loadMs 6612/6505/
6680，elements 1163-1613 完整加载）实证 mutex 全部干净——h_clone 15-19ms/
h_map 0.4-0.6ms/h_mut、h_snap 微秒级。终 IX 的 0.9ms h_total 读数来自
截断窗（elements=46，loadMs=3016 异常窗），「沙箱侧 444ms = 等待伪影」
判断撤回——**等待即真实计算**：h_total 3121/1665/2849ms，其中 h_view
占 85-95%。

**gBCR 视图计算真根因链**（viewrect_compute 1905/1033/2113ms × 14/9/15）：
- `pending_view_selector_rect` 走 **compute_bridge_layout_fresh**
  （LayoutEngine::new + 全页 compute_with_img_intrinsic）——**蓄意选择**：
  在档注释（rect 触发点 7825-7830）——增量路径 class 变更 dirty 不传播
  同父后续兄弟（inline-block 后续兄弟 x 退回容器起点，WPT scroll-behavior
  scrollIntoView rect.left=8≠508 实红）；
- 每次代际变更（装载期 mutations 流 ~14 批）× 136ms 全页布局 =
  **1.0-2.1s/load**；另有 ens_cascade_inc 67ms×6-12 = 0.4-0.8s、
  ens_pseudo 279-415ms、parent_time 387ms×56k（shim 遍历风暴随页大小
  线性）。

**实施路径（精确单点）**：`pending_view_selector_rect`（computed_style_cache
 7833）与 `pending_view_selector_scroll_overflow`（7926）切
  `compute_bridge_layout`（增量臂：PERSISTED_ENGINE 双槽 + sync_dirty
  tracker，生产默认已在档）——**前置条件 = 增量臂 parity 缺口补全**
  （在档清单：R695/R2091 二趟重写、AR clamp、BFC float 与 containment、
  quirks fill、grid_resolved_tracks/paint_skip/viv 空；已知实红
  scroll-behavior 兄弟传播）。布局引擎多日项目，gBCR 几何为用户可见面，
  缺口未清前切增量 = 已知错误几何上生产。

**探针资产入库**：rect_bridge 三 handler 锁分段计时（h_map/h_mut/h_snap，
ZW_RECT_TIMING 门控零生产成本）——本次归因工具面。

**归账**：zero-engine 128 = 水位 127 + 1 协作批预存红
（svg_img_settle_density_r5277，checkout HEAD 铁证同败，r5277 协作域）；
fetch ±2 并行波动在档。本轮探针改动 checkout 对照零行为差异。

## 刀 9z-F 实验归档：兄弟传播 + 视图路径切增量——红即回退，parity 缺口清单实证扩面（2026-12-29 终 XI）

**实验内容**（按终 X 路径首项）：① style-dirty 同父后续兄弟保守过标记
（LAST_SYNC_DIRTY 喂入扩面，级联 changed 集不动）；② 
pending_view_selector_rect + pending_view_selector_scroll_overflow 切
compute_bridge_layout 增量臂。

**结果：红即回退**——engine 全量 130（+2）：test_ilb_dt_dd_pre_pins /
test_ilb_shell_tail_vispad_pins 双红。**增量臂 parity 缺口清单实证扩面**：
contenteditable/selection-pin 流（ilb 族）亦有分歧——在档清单
（R695/R2091 二趟重写、AR clamp、BFC float/containment、quirks fill、
grid 面）之外新增 ilb pin 面。fresh 臂安全网生效，回退零残留
（实验脚本 target/sibprop.cjs + flipincr2.cjs 在档可重放）。

**前置条件确认加深**：增量臂可接管 gBCR 视图路径的门 = parity 缺口
清单清零 + ilb pin 面收口——布局引擎多日项目（每缺口需独立勘根+
WPT 锚+全量腿验证）。**1.0-2.1s/load 池在缺口清零前不可安全触达**。

**归账**：current HEAD 失败 130 = 水位 127 + 3 协作批预存红
（svg_img_settle_density_r5277 + ilb 双例，后者来自协作
3312189d7 ilb C+F 外迁族刀——checkout 对照铁证，均在协作 editing/
svg 域）；fetch ±2 波动在档。本轮零代码残留（探针 h_map/h_mut/h_snap
已于 76cd833ff 入库）。

## 刀 9z-F 第二轮归档：基线错配修正 + 判别实验——current HEAD 该流基线本身红（2026-12-29 终 XII）

**基线错配修正（第一轮回退归账反转）**：9z-F 首轮回退基于错误对照——
eng-e3lock（128，pre-rebase HEAD 无协作 ilb 测试文件）vs 实验跑（130，
rebase 已携协作 3312189d7）。正确对照（eng-e3f vs eng-e3r，同 HEAD
76cd833ff）= **失败集 identical——首轮实验实为绿，回退系误归因**。
教训入档：实验对照必须锁定同 HEAD 基线（rebase 落地协作批次后基线
文件即失效——「commit 二分锁定跑法」教训的基线版）。

**重施 + 判别实验**：重施兄弟传播 + 双 site 切增量（脚本在档），
engine 全量 130 = 回退基线 identical（零新红 ✓）。构建精确锚测
（inline-block 双子 SetStyle 100→400，断言 #b.left≥300——原始缺陷
形态端到端复现）。**判别结果：fresh 路径同样 l1=8**（期望 408）——
**current HEAD 该流基线本身红**：inline-block 兄弟 + style 变更的
几何在 fresh 全量布局下即错，与协作 3312189d7 ilb 双红同域（协作
in-flight 批，own tests 亦红）。实验在红基线上不可评估 → 二次回退
（零残留；锚测逻辑在本条目在档可重建）。

**交接图更新（取代终 IX 优先级）**：gBCR 池（1.0-2.1s）实施门不变
（增量臂 parity 清零），但**首项改为「该流 fresh 基线复绿」**——
inline-block 兄弟 + style 变更几何在 fresh 全量下即错（l1=8≠408），
归协作 ilb/editing in-flight 域（其 own tests 同红实证）；fresh 复绿
前，增量臂任何实验均不可评估。锚测重建法：SetStyle 100→400 +
#b.left≥300 断言（本条目）+ part127 脚手架（sibprop-test4.txt
失败输出含完整环境）。

**归账终版**：130 = 水位 127 + 3 协作预存红（svg_img_settle_density
_r5277 + ilb 双例）±fetch ±2 波动——全部协作域，本会话零回归；
probe 资产（h_map/h_mut/h_snap 分段 + win-agg 多窗中位协议脚本）
在档。

## 刀 9z-G A/B 判决：parity 缺口在 bilibili 真页大规模显现——增量切换 NO-GO 定谳（2026-12-29 终 XIII）

**实验**：重施 9z-F（兄弟传播 + 双 site 切增量）+ A/B 等价探针
（ZW_RECT_AB_DIFF 门控：同一视图 doc/styles 上增量布局 vs fresh 全量
布局的全 rect 表分歧审计，<0.5px 容差）。两完整窗（loadMs 6523/6550，
elements 1539/1422）。

**判决数据（W2，15 次 view_rect_miss）**：
- 首查（bootstrap full）：fresh_n=470 = inc_n=470，**divergent=0**——
  全量计算逐位一致 ✓；
- 后续增量更新查询：fresh_n=481-514 vs **inc_n=1541-1840**（增量 taffy
  树累积陈旧节点盒，含已删/重建元素），**divergent=1357-1656、
  max_delta=800px**——样本 x 偏移恰为 260px 栅格列宽倍数（520/780/260
  系统性错列）= **R695/R2091 族 grid track 重算缺口在本页实 manifestation**；
- 两窗一致（W1 同形态 6 miss）。

**定谳**：增量切换对 bilibili **NO-GO**——parity 缺口不是边缘场景，
在目标页装载窗即大规模显现（~90% 表项错位，含 800px 级错列与陈旧
节点）。fresh 臂回退零残留（engine 130 = 协作域基线 identical）。

**交接图再更新（取代终 XII）**：1.0-2.1s 池实施门 = 增量臂两类缺口
收口：**(i) taffy 树生命周期**（陈旧节点盒累积——树 GC/差分同步缺口，
inc_n 481→1840 实证）；**(ii) grid track 增量重算**（260px 列错位——
R695/R2091 族）。**A/B 探针（abprobe.cjs + absink2.cjs 在档可重放）
即该项目的验收工具**：缺口修复每步以 [rect-ab] divergent=0 为准，
清零后切 pending_view_selector_rect/scroll_overflow 两 site 即兑池。

**归账**：engine 130 = 协作域基线 identical（svg_img + ilb×2 预存）；
本轮零代码残留（A/B 探针随 flips 一并回退，脚本在档）。

## 增量臂三层缺口解剖完成——[incr-layout]×[rect-ab] 同窗因果关联（2026-12-29 终 XIV）

**方法**：9z-F 实验态重施，同窗捕获 [incr-layout]（dirty/full/structural/
reason/ids/layout_ms）与 [rect-ab]（divergence）各 14 行，1:1 因果关联
（loadMs 7100，elements 1360）。

**修正**：增量臂实际已介入且**生效**——structural=true 全 14 次，
dirty 喂入工作（877-2060 脏节点），增量布局 12-34ms vs fresh 136ms
（**4-10x 单次提速实证**）。终 XIII 的「NO-GO」精化为三层缺口定位：

- **Gap A（树累积）**：structural diff（9r）成功但残留陈旧盒——
  inc_n 481→1541-1840 跨代累积（含已删/重建元素）；
- **Gap B（dirty=0 陈旧复用，4/14 代）**：chained-replay 臂
  collect_handle_view_changes 对已变更代返回**空 changed** →
  增量级联跳过 + dirty=0 → **styles 与 layout 双 stale**——gCS 正确性
  bug，**疑似协作 ilb 双红（3312189d7 own tests red）同根因**
  （inline-block + style 变更 + 几何 pin 读正是该形态）；
- **Gap C（栅格重算）**：dirty>0 代仍 260px 列错位（R695/R2091 族）。

**单次成本实测**：增量 12-34ms vs fresh 136ms——三层缺口清零后
14 次 × ~20-34ms ≈ **0.3-0.5s/load（池兑现预期）**，另 gCS stale
correctness 红利（Gap B 修复外溢）。

**下一会话入口（优先级）**：
1. **Gap B 勘根**（最高价值——correctness 外溢 + 可能解协作 ilb 红）：
   collect_handle_view_changes 对 chained-replay slice 的空 changed
   形态（handle→node 解析 miss？mutation kind 未映射？）；
2. Gap A：9r 树变异的陈旧盒清理（doc-vs-cache 差分后 prune 缺席）；
3. Gap C：grid track 增量重算（R695/R2091）。
每步验收 = [rect-ab] divergent=0（abprobe/absink2 在档）+ 全量腿。

**归账**：本轮零代码残留（实验态未提交，脚本 sibprop/flipincr2/
abprobe/absink2 在档可重放）；engine 130 = 协作域基线 identical。

## 增量臂 Gap A 架构级定谳：fresh=2500 行布局变换 vs ensure=60 行 DOM 镜像——不可调和（2026-12-29 终 XV）

**Gap A 根因闭环**：`build_subtree`（tree.rs 4006-6485，~2500 行）并非
DOM↔taffy 1:1 映射，而是**布局变换**：R109 inline 分段/匿名盒
（new_with_children 5749/5787）、hoisted atomics（5675）、表匿名 cell、
shadow slot 重分配（5348/5363）——**文本节点跳过**（tree.rs 头注 line 4，
由 inline 通道 R109 承接测量）。增量 `ensure_taffy_subtree`（60 行）
对全部 doc 子节点（含 TEXT）建 default-style 叶——文本盒 +1000、
inline/R109 变换结构缺失 = **1541-481 ≈ 1060 差值精确吻合**，且
R109 变换面缺失解释 800px 栅格错列（匿名盒结构不同源）。

**架构结论**：增量正确化需「**变换后树持久化 + 变换级 dirty 差分**」
——持久化 build 产物拓扑（含匿名/R109 盒的 node→taffy 映射），dirty
从 DOM 面映射到变换面子树——属渲染管线核心重架构（**周级**，非日级）。
60 行镜像 ensure 在架构上不可逼近 2500 行变换（每层变换都有几何后果）。

**1.0-2.1s 池终局定性**：gBCR 视图计算池的兑现路径只剩两条——
1. **变换后树持久化增量的重架构**（周级，layout-engine 核心）；
2. **worker 视图布局整体退役**：rect/gCS 几何读改走 renderer 权威面
  （快照/IPC 通道化——强制布局语义需 renderer 侧 flush 协作，架构
  同样大）。
两条均超出本会话与单刀边界。**全部证据链、验收工具（A/B 探针
divergent=0）、缺口解剖（A/B/C 三层）已在档**——后续工程从本 RFC
终 VIII-XV 序列直接立项。

**会话终版归账**：本序列交付=载入构成归因 + 杠杆池精确定位
（gCS/gBCR ~0.5-2.1s）+ 三层缺口解剖 + 架构级定谳 + A/B 验收工具；
红线保持（engine 130 = 协作域基线 identical，零本会话回归）；
实验零残留（全部脚本在档可重放）。

## 网络时间线归因：关键路径 ~1s，引擎侧 ~4.6s 为剩余主项（2026-12-29 终 XVI）

**方法**：browser stderr 全量转储（fetch scheduler INFO 行 96 事件，
renderer 网络日志汇入同管道）——verify-timeline.mjs 在档可重放。

**时间线（单窗 loadMs=5637）**：
- nav→doc done 295ms（161KB）；CSS 393KB 40ms；主 JS 包
  **index-48c13370.js 1.68MB** 秒级到位；关键路径子资源 ~1s 完成；
- fetch 完成桶：0s×10 / 5s×24 / 6s×4 / 7s×8 / 10s×2——5s+ 尾部=
  图片长尾（banner PNG 1MB、archive PNG 838KB 等，载入后懒加载，
  不在 load 关键路径）；
- **load 事件 5.6s − 关键网络 ~1s = 引擎侧 ~4.6s**：已归因 style
  ~0.25s + JS module/桥 ~1-2s（gCS/gBCR 族含内）；余 ~2.4-3.3s 为
  renderer layout/paint/decode/IPC 未细分（无 resident 分段探针）。

**载荷事实**：主 JS 包 1.68MB（Chrome 同载，执行差 = V8 tiering 与
bridge 成本差）；CSS 393KB 单文件；图片长尾为懒加载非关键路径。

**下一步归因工具**：renderer 主循环分段（layout/paint/decode 帧级
计时探针）——剩余 ~2.4-3.3s 未归因面的入口；现有 ZW_FRAME_* 探针
输出面在 renderer 子进程 stderr（verify-timeline.mjs 的 browser
stderr 管道未汇入，需 renderer 侧文件 sink 或管道接线）。

## 帧发布时间线捕获：266→4730ms 零帧窗定谳（2026-12-29 终 XVII）

**工具**：ZW_FRAME_PUBLISH_TRACE 扩展文件 sink（runtime.rs
FRAME_PUBLISH_SINK，MODULE_TIMING_FILE 同型——renderer 子进程 stderr
不汇入浏览器管道，文件面唯一可靠通道）。17 帧/11s 全时间线在档
（fp-bili.txt）。

**帧时间线（loadMs=5039 窗，T0=首帧发布）**：frame1@0 → frame2@266 →
**frame3@4730**（**~4.5s 零帧窗**）→ frame4@4805 → frame5@6216 → ...
→ frame17@10897。load 事件（~5039ms）落于 frame3-4 间。

**零帧窗归因**（266-4730ms 与既有归因交叉）：内联模块执行 ~0.7-1s
（含 gCS/gBCR host 往返池 1-2s）+ style 全量 ~0.25s + worker 视图
fresh 布局 ×14（1.0-2.1s 池）+ renderer 自身 layout/paint——主引擎
阻塞段无帧可发，与终 VIII-XV 全部归因闭合。

**定谳**：bilibili 装载 11s 内仅 17 帧发布（正常应 ~60fps 连续），
装载体验劣化的直接形态 = **长阻塞段间的稀疏帧**——零帧窗内的
最大单项即 9z-G 已定谳的 worker fresh 布局池（1.0-2.1s）与 JS/桥
族（~1-2s）。两者实施路径不变（终 XV 双路径）。

**探针资产**：FRAME_PUBLISH_SINK 入库（ZW_FRAME_PUBLISH_TRACE=路径
即得帧时间线；=1 落 tracing INFO 旧行为）。

## 全账本闭合：renderer 每帧全页重算 = 首项 2113ms（2026-12-29 终 XVIII）

**方法**：ZW_JS_WORKER_CENSUS（nav-phase sink，统一钟域）单窗五仪表并跑
（+RECT_TIMING/HOST_CALL_TRACE_MS=1/MODULE_TIMING/FRAME_PUBLISH_SINK），
loadMs=3442 窗（elements 1031）。

**14 帧 phase frame 累计**：parse 29 + **style 845** + **layout 1268** +
paint 167 = **2578ms 管线总账**——top 帧 total 220-259ms/帧（每帧全页
重算：style ~60ms + layout ~90-136ms）。**renderer 自身每帧全页重算
（style+layout 2113ms）超过 worker gBCR 池成为首项**——装载期 14 帧
均走全页级联+全量布局（bilibili boot 结构性变更密集，增量臂退全量）。

**完整账本（重叠项注意）**：renderer 管线 2578ms（首项）+ worker 桥
（viewrect 646×8 + ens 级联 663 + h_view 949）+ JS module exec 912ms
（inline 105 + index 807，方差宽）+ host-call ≥1ms 2181ms（跨全程
重叠）——loadMs 3442 内引擎侧归因完成度 ~90%，网络关键路径 ~1s（终
XVI）+ 引擎侧 = 全账。

**杠杆重排（终版）**：
1. **renderer 每帧全页重算 2113ms**——增量臂（style_incremental +
   compute_incremental）在结构密集装载窗退全量；Gap A/C 同源
   （变换树持久化），修透则 renderer+worker 双通道同收益；
2. worker gBCR 池 ~0.6-1.0s（本轮实测低于此前 1.0-2.1s 估计——
   方差窗差异，以本窗五仪表同窗数为准）；
3. JS module exec ~0.9s（index.js 807ms——V8 预热/tiering 域）。

**验收工具面完备**：census nav-phase sink（phase frame 行）+
FRAME_PUBLISH_SINK（帧时间线）+ [rect-ab]（增量等价）+ RT/HOST/
MODULE 文件面——全账本可单窗复测。

## 增量臂 Gap A 修复尝试归档：变换面枚举定谳——补丁式修复不可行（2026-12-29 终 XIX）

**实验**：ensure 镜像 fresh 包含谓词两轮——①元素子过滤（文本叶剔除）；
②谓词精化（+synthetic 保留，k178 伪元素盒面）。①破坏 flex 文本项
（sync_uptodate_new_html_anchor 红）后叫停——**fresh 构建对 flex 容器
非空白 TEXT 子建匿名叶**（tree.rs 5502-5517 new_leaf_with_context +
taffy_to_dom 映射实证），元素过滤弃之即红。

**变换面枚举（build_subtree 实证，ensure 缺失清单）**：
- flex/grid 容器：非空白 TEXT 匿名叶 + order 排序 + contents 透明
  提升（5442-5496）；
- display:none → Display::None 隐藏叶（4018-4028，非跳过）；
- closed select option/optgroup 抑制（4040）；
- R109 inline 分段/匿名块（5546+）、hoisted atomics（5675）、
  run-in、表匿名 cell/row（R5243）、shadow slot 重分配；
- 替换元素 sizing 臂族（R1363/R3800/R3801/刀k531/R4216 等）。

**定谳**：ensure 与 build 的差异面 = 上述变换的**并集**——逐规则
镜像即重实现 build_subtree。Gap A/B/C（树累积/陈旧复用/栅格错列）
均为该架构差的表象。**补丁式修复不可行，定谳为周级重架构项目**
（变换后树持久化：持久化 build 产物拓扑 + 变换级 dirty 差分，或
worker 视图布局退役）。验收工具（A/B 探针 divergent=0）与缺口
解剖（终 VIII-XIX）已完备在档，项目立项可直接引用。

**本轮零代码残留**（实验两轮回退净，脚本 gapA/gapA2/flipincr2/
sibprop/abprobe/absink2 在档）；engine 130 = 协作域基线 identical。
