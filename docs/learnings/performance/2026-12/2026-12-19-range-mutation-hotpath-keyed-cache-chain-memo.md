---
date: 2026-12-19
modules: zero-engine, tests/wpt-runner
---

# Range 变异热路条目级键缓存＋祖先链 memo——三级鲸探针分解协议

## 问题描述

`dom/ranges/Range-mutations-dataChange.html` 在 ×3 超时预算（270s）下 1500 Pass 即截断（全页 ≈2808），per-test 均值 ~148ms。该页每子测调用 `setupRangeTests()` 全量重建 DOM（含 6 段落＋CDATA/XML 文档），深度增长使 live Range 注册表（`__zwLiveRanges`，8192 WeakRef 环）随页推进到 ~600-800 条目；每个变异 op（removeChild/insertBefore/appendChild/replaceData）触发 `_zwAdjustRangesForData/Remove/Insert`（R260/R262/R263）对注册表全扫。页面预算耗尽点＝热路成本 × 注册表深度 × 每页子测数。

## 根因分析

adj 谓词（sameNode260/inRemovedSubtree262/sameParent263 等）的键域比对每条目每次**现读** `__zwHandle`/`__zwSelector`/父容器 `__zwSelector`——每次都是 proxy get trap 全链（合成探针实测 ~1-2µs/读，每条目全链 ~7-14µs）。而条目的键值在其容器版本不变时是不变量：重建型页面里容器版本变化远稀于 adj 调用，现读是纯浪费。

定位方法论上的弯路：R260 单独键化后**真实页 0 变化**（1471≈1500 噪声带）——鲸不止一处。直接换下一刀会盲飞；需组件探针分解：stage 探针 v7 洗清 Selection 面（0-30µs/次，排除），v8 把 setupRangeTests 分解为 removeDiv/insertDiv/appendChild 等组件逐项计时，确认 removeDiv 8.6ms（R262 扫）＋insertDiv 4.5ms（R263）＋appendChild×7 各 1.25-1.6ms 全部深度增长＝R262/R263 是载体，setup 重建占 per-test ~75%。

## 解决方案

1. **条目级键缓存** `_zwKeysOfCached(rgK, contK, slotK)`：per-(条目, 容器版本) identity 锚（`rgK[aKey]===contK` 才命中），四键 {h, os, ph, ps} 存非枚举 `defineProperty` 槽（不污染 for-in/序列化）。容器版本不变即复用，版本变即重读——正确性不依赖跨版本推理。
2. **R352 判定键入缓存变体** `_zwDeadContainer352k`：只缓存 trap 读的键输入；removed 表查询与 live 父链 walk 仍现查——缓存边界收在「确定是不变量的读」上，不扩大到可能外部失效的查询。
3. **R262 祖先链 memo** `_rkh<slot>`：`inRemovedSubtree262` 上行 walk 一次捕获 hop 节点＋每 hop {h, os} 键（≤128 hop），verdict 循环改为逐 hop 键比对＋sel 域 root 校验。失效完备性论证与 R351 root cache 同构：任何会改变某条目祖先链的移除，按 pre-remove 规则会重写该子树内条目的容器 → identity 锚同步失效，memo 不可能跨失效存活。
4. **残差登记**：切掉 setup 项后 per-test 仍 ~90ms 未归因（疑 MO 记录队列同步长 turn 堆积、_zwTextEls、R140 live-NL refresh O(registry)）——登记下轮 v9 探针，不并入本刀。

## 效果与验证

solo dataChange 1500→1823（×3 预算仍截断但 +21.5%）；探针 @reg601 removeDiv 8.7→5.3ms、append/detached-build −63~67%、setup-full 44.6→25.2ms。行为保持验证＝双臂三腿电池（dom/ranges＋nodes＋domparsing）common 页域 GONE-F/NEW-F/T-new/aonly 全零＋marker 字节门，落库 diff 与冻结补丁逐字节恒等（bce482fd4）。电池 A/B 判读按 common 页域收缩：B 快臂同 cap 多跑页属 cap 截断伪影桶，不计 NEW-F。

## 避免方式

- 热路键化刀先问「键在什么窗口内是不变量、版本由谁递增」；缓存槽一律非枚举，避免污染枚举面（显影器：raw 回显 canonical 化）。
- 单刀不移动真实页 ≠ 刀无效：先探针分解出鲸谱（组件级计时），归因到载体再组合刀；合成探针收益必须回真实页复测才算归因闭合。
- registry-scan 型 adjust 的复杂度上限是 O(注册表)——预算截断型页面先测注册表深度增长曲线，再决定键缓存 vs 增量索引。

## 后续预研（2026-12-20）

[Range 增量端点索引方案](../../../research/research-zeroweb-range-incremental-endpoint-index-2026-12-20.md) 研究节点反向桶、稀疏祖先索引及桶内 offset 惰性更新，并给出 Selection/GC 契约、完整慢路径与索引一致性要求、30 类定向回归和固定预算整页验收。方案尚未实施或实测；本文缓存结果与 v9 残差记录保持原口径。
