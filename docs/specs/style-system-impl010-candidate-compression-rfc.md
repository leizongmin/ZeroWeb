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
