# RFC：原生 DOM 路由切片——页面对象接入 dom_bindings（P1b 路由延续）

**版本**：v0.1 草案
**日期**：2026-12-25
**前置**：`docs/specs/p1b-v8-native-bindings-rfc.md`（方案 C 混合已批准实施，dom_bindings 生产化完成）；`mod.rs:11` 挂账「run_page_scripts 生产接线（live Document 共享 + V8Sandbox 上下文安装）为下一切片」
**状态**：草案——待用户批准后按 §5 分阶段推进

---

## 0. 执行摘要

- **一句话目标**：让页面 JS 可见的 DOM 对象从「shim proxy（get/set 陷阱 + `__zw_*` 字符串 wire）」迁移到「dom_bindings 原生对象（V8 accessor 直读 Rust DOM）」，绕开逐操作 25-30x 读取税。
- **实测依据**（2026-12-24/25 测量基建，见 learnings 2026-12-24 文档）：
  - 同页 CPU 差 **5.6x**（JS 线程 2.7s vs Chrome 0.48s，1ms 采样签名级）；
  - 逐操作 DOM 读税 **25-30x**（200k 属性读 186-200ms vs Chrome 5-9ms；600k 次 `__zw_get_attr_handle` wire 铁证）；
  - 装载期 trap 入口 953k、宿主 wire 59,843 次 ~470ms；
  - loadMs 差距 ~3.3s（3926-3996 vs Chrome 537-648）的主体。
- **本期范围**：设计文档 + 分阶段切片定义（§5）。**不在本期范围**：任何代码改动（每切片独立审批/实施/A/B）。
- **核心约束**（继承 P1b RFC §0）：增量可回滚（每切片独立 revert）、测试不退化（14k+ engine 测试 + WPT dom/encoding/html 语料 + reftest）、GC 安全（weak handle + 代际校验既有机制）、单文件 ≤2000 行。
- **诚实边界**：预计多会话工程（每切片 1-3 天）；中途任意切片停下都保持全绿可回退。

## 1. 现状盘点（2026-12-25 审计）

### 1.1 两个互不相通的 DOM 对象世界

| 世界 | 构造 | 消费方 | 状态 |
|---|---|---|---|
| shim proxy | `_makeProxy`（get/set 陷阱 + 953k 入口/装载 + `__zw_*` wire） | 页面代码、shim 内部机制 | 生产唯一页面对象 |
| dom_bindings 原生 | `install_dom_bindings` ObjectTemplate（accessor 直读 Rust DOM） | dom_bindings 自测（escape-hatch 直呼） | **已安装未路由**——`__zw_native_get_document` 等工厂全局在位，shim 零引用（仅 part03:2460 注释） |

webview（webview.rs:4238）与 worker（js_worker.rs:1566）均在脚本前安装；生产路由切片（`mod.rs:11`）从未执行。

### 1.2 shim proxy 承载的页面可见行为面（迁移即移植面）

FORM named-first 具名门（s433）、custom elements 机制（registry/upgrade/反应器）、expando 身份（R3042 set trap symbol/own 面 dégénérescence 防护）、live collections（HTMLCollection/NodeList 融合视图 R51c/R334 pending-apply overlay）、`__zwHandle`/`__zwSelector` 身份域、继承 DOM API 全集（遍历/范围/选择/编辑…part01-06 共 ~21 万行）。**任何切片先盘点该 API 面在 shim 的实现形态，再决定原生补齐或委托回 shim。**

### 1.3 装载窗口签名级归因（Stage 0 后基线，2700 ticks）

JS 线程 2.7s：引擎 shim 胶水 ~30%（`_io_rectFromSelBatch` 8.1%、`get` 4.8%、`_fcKind` 3.0%、gCS query 2.9%、load_module 2.1%、陷阱 1.8%、`querySelectorAll` 1.2%…）+ 页面函数 + native top 57%（V8 内建嵌入段）+ ntdll 16.5%。TextDecoder 快路已落地（decode 消失出 top-20）。

## 2. 目标架构

延续 P1b **方案 C 混合**：**原生 DOM node 对象为页面可见主对象**（NodeId 内部槽 + accessor 直读），高层行为面按 §5 切片逐域补齐为原生方法/委托。shim 不删除：

- shim 的**非对象面**继续服务（mutation 记录、drain record、HTML 解析管线、文本选择/编辑引擎、CSSOM 等与对象身份无关的机制）；
- shim 的**对象行为面**逐域迁移为 dom_bindings 原生方法；未迁移域经「原生对象上的 shim 兼容槽」委托（对象携带 `__zwShimSel` 内部槽，未迁移方法首查原生、miss 后调 shim 对应 wire——**混合分派**，单 API 粒度可回退）；
- mutation 记录契约不变：原生写入面（setter/方法）仍向 `mutations` 队列记录 `DomMutation`（renderer live-doc 同步与 drain record 依赖此契约，§4-G3）。

## 3. 分派设计（混合，单 API 粒度回退）

```
page: el.className
  → native accessor（ObjectTemplate accessor，直接读 Rust DOM）   ← 已迁移域
page: el.someUnmigratedProp
  → native get 缺席 → internal-slot 兼容分派
  → shim wire __zw_<op>(sel, prop)（既有字符串桥）               ← 未迁移域
```

- 原生对象携带内部槽[1]=NodeId、槽[2]=selector 派生串（shim 兼容分派与既存 `handle_selector_map` 消费面复用）。
- `document` 全局 = `__zw_native_get_document()` 单例（escape-hatch 已铺路，mod.rs:762）。
- 工厂（createElement/querySelector*）为原生方法；产物即原生对象（身份经 gc.rs 既有身份映射）。

## 4. 正确性门（G 系列，每切片落地门）

- **G1 测试全绿**：engine 14k+（既有红基线 111F 除外，HEAD~1 交换法核对）、renderer/js_worker 基线（15F 同法）、encoding/dom 相关 WPT 语料子集不退化。
- **G2 行为对照**：每迁移 API 配 shim-vs-native 双臂 pin 测试（同断言双通道）。
- **G3 mutation 契约**：原生写入面记录 `DomMutation` 与 shim 写面逐字段一致（renderer apply/drain record 消费方回归）。
- **G4 身份域**：`__zwHandle`/`__zwSelector` 桥、CE registry、expando 面在原生对象上的等价机制（先盘点后迁移）。
- **G5 验收测量**：`ZW_PROF_HIGH_RES_TIMER=1` + `v8prof-attr.mjs` 签名级采样——每切片 A/B（≥4 对交错）：目标函数 tick 份额下降 + JS 线程总时长下降 + loadMs 方向一致；trap 入口计数（`__zwTrapGetBodyRef` 等）随迁移域递减。

## 5. 分阶段切片

| 切片 | 内容 | 规模 | 验收 |
|---|---|---|---|
| **S-A 路由开关** | worker+webview 双路径：`ZW_NATIVE_ROUTE=1` 时 shim 引导臂把 `document`/`window` 关键全局指向原生单例（未迁移面经 §3 混合分派）；默认关零变化 | ~1-2 天 | G1+G2(document 读面)；A/B 计数基线 |
| **S-B Element 读面** | nodeType/tagName/id/className/textContent/attributes/getAttribute 系 accessor 迁移（25-30x 税主源） | ~2 天 | G2 双臂 pin；逐操作税 A/B（dom-bench.mjs 读 loop 对比） |
| **S-C 树变更面** | appendChild/insertBefore/removeChild/childNodes/innerHTML（原生写面 + DomMutation 记录 + pending-apply overlay 兼容） | ~3 天 | G3 回归（drain record/live collection 钉面）；G4 身份域 |
| **S-D 事件与 observers** | addEventListener/事件派发/IO-MO-RO 回调接线（对象身份从 proxy 换 native 的消费方适配） | ~3 天 | G1+G2；事件语义钉面 |
| **S-E CE 与 forms** | custom elements registry/upgrade + FORM named-first 门（shim 最复杂行为面，最后迁） | ~3-5 天 | WPT ce/form 语料 |
| **S-F 收尾** | 默认 flip（`ZW_NATIVE_ROUTE` 默认 1）+ shim 代理路径退役评估 | ~1 天 | 全量测试 + A/B 总验收 |

### §5.1 S-B 设计前置精化（2026-12-25 审计）

**已落地前置**（S-A.0/S-A.1，8715d42b7/620b0b16b）：`__zwNativeDoc` 单例引用外布 + `__zwShimSel` 身份桥（`unique_selector_for_node` 派生）+ `__zwNativeWireGetAttr` 混合分派骨架（selector 域 `__zw_get_attr` wire 回落——首轮误用 handle 域回调经钉测定位修正）。

**S-A.2 原案否证（关键）**：把 shim attr 读臂直替换为**现有**原生 accessor（快照源直读）会破坏 R3030 读后写语义——wire 回调（`__zw_get_attr_lw`）已含 pending-mutation overlay（latest-wins 队列 consult，callbacks.rs:4538-4582），原生 accessor 只读快照源。`_zwRawIds` 仅 surrogate 边角回填（part04:6844）= 普通 id 逐读走 pending-aware wire 是**既定正确性设计**非 bug。

**S-B 正确实现 = pending 视图集成的 accessor**，机制二选一：
- **B-0（推荐前置，~1 天）handler 抽取**：把 `__zw_get_attr_lw` 的 handler 构造从 `register_dom_callbacks` 闭包中抽为 `pub fn make_attr_lw_handler(dom_html, mutations, ...) -> Arc<dyn Fn(&str, &str) -> Option<String>>`（selector, name → pending-correct 值），经 `install_dom_bindings` 新参注入 dom_bindings，存 gc.rs thread-local；原生 `id`/`className`/`getAttribute` accessor 改调 `handler(sel, name)`——**零 marshaling**（V8 accessor 直收对象+名，返 V8 串），保留完整 pending overlay。
- **B-1（备选，风险高）视图直查**：accessor 内 `unique_selector_for_node` → attr-fresh 视图（`with_query_view_doc_attr_fresh`）重解析 → 节点属性直读。陷阱：结构 pending（插入/移除）使派生选择器在重放视图中**漂移**（nth 位次改变）→ 误绑节点。仅当 S-C 树面迁移完成后（原生写面不再依赖 shim 结构 pending）此风险消散——排序依赖：B-1 需 S-C 先行。

**身份桥边界记录**（S-A.1 钉测实证）：`unique_selector_for_node` 派生选择器经 shim querySelector 重解析到同一节点 ✓（无结构 pending 窗口内）；`__zw_get_attr_handle`（handle 域回调）对该选择器恒空——selector/handle 双域回调不可混用（首轮实现误用经钉测定位）。

### §5.2 S-A.2 载体路由 flip 否证（2026-12-25 A/B 实测，已回退）

**实施尝试**：载体值属性块（namespaceURI 臂后）插路由 flip 臂——`__ZW_NATIVE_ROUTE=1` 时 className/id 读经 `__zwNativeElFor(sel)`（`__zw_native_query_selector` 派生原生对象 + per-sel 缓存）走原生 accessor。

**A/B 实测否证**：route ON 下 shim-proxy 读 **102/65ms vs OFF 60ms（劣化）**。根因：shim 既有 `_classCache`/`_zwRawIds` 写穿缓存使 className 读 ≈30-50ns（缓存命中），而 flip 路径（SVG 门 + 对象缓存查找 + 原生 accessor memo 查（String key 分配））≈150-250ns——**shim 级缓存已快于原生路由读**。原生 accessor 的 2-3x 优势仅在**无 shim 缓存的读面**成立（S-B.0 直读形态已实证 18-19ms vs shim 57ms）。

**策略修正（RFC §5.1 增补）**：路由 flip 的目标面修正为「无 shim 级缓存的通用 API」——`getAttribute(name)` 泛化 wire（无 per-key JS 缓存）、低频复杂 API——而非 className/id 等已有写穿缓存的反射属性。反射属性的原生化收益要等 S-C 原生写面落地后（写路径同步原生缓存，读路径直读）——排序依赖再次指向 S-C。

**同轮其他落地**：js_worker flag 注入顺序修正（原 shim 装载后置位 → 引导臂装载时读不到 → `__zwNativeDoc` 永不外布的生产 bug，bench ON 臂空转暴露；改 shim 装载前置位 ✓ 实测外布生效）；reset 臂 `__zwNativeRouteReset` 缓存清钩子（为后续路由增量预留）；`ccprobe` 逐读 wire 计数法（探针定缓存命中/穿透的有效工具，沉淀 target/classcache-probe.mjs 形态）。

### §5.3 路由 ON 装载窗写风暴劣化实测（+31% JS ticks，S-B accessor memo 设计缺陷证据）

**同批双跑签名采样**（bilibili 6s 探针，ZW_PROF_HIGH_RES_TIMER=1，probe_pre 插桩两腿一致）：route OFF 2645 ticks vs route **ON 3466 ticks（+31%）**——route ON 在装载窗**更慢**。机理：S-B.0 accessor memo（键=源对+count+drain/view 代际）在**写风暴**下全量失效——装载期 mutation count 逐写 bump → memo 每读 miss → 每读重做 selector 派生（树走+串构造）+ attr-fresh 视图查询；而 wire 通道的 `resolved_attr_lw`/ATTR_LW_MEMO 有**增量推进**（同视图键下只扫新增区 `[prev..count)`，轻推高效）。

**S-B 修正方向**：accessor memo 改增量失效——count 推进时只扫 `mutations[prev..count)` 并作废匹配 (node,attr) 键（每写一次视图定位，读多写少场景均摊优）；或 accessor 改经 `resolved_attr_lw`（复用其增量 memo，但需 shim sel ↔ unique sel 键统一——身份桥延伸项）。**在 S-B 修正落地前，route ON 生产启用被本次数据否决**（默认关维持）。

### §5.3.1 修正落地（2026-12-25，同批双跑复测验证）

**实施**（element.rs 重写）：memo 改 per-node 增量失效版——`PENDING_ATTR_READ_STATE`（源对 + drain/view 代际 + scanned 推进位 + per-node `PendingNodeAttrs { attrs }`）：
- 增量扫描 `[scanned..count)`：attr 写（SetAttr/RemoveAttr/SetStyle/RemoveStyle）→ selector 在原生源解析到的 node 条目**移除**（该 node 后续读 miss → consult 重取 pending 值）；解析失败跳过（节点不在原生源，不可能命中原生锚定条目）；结构性写（SetInnerHtml/SetOuterHtml/Remove）→ per_node 全清（选择器位次重映射，保守方向）；SetFormValue/SetText 等不触属性面跳过。
- 读：per-node 条目命中即答 tri；miss → selector 派生 + attr-fresh consult + 回填。
- id 名读不走 memo（快照读，身份属性补偿链权威限制不变）。

**复测**（同批双跑 bilibili 6s）：route OFF 3136 ticks vs ON **3040 ticks——+31% 劣化消除**（loadAt 双腿 2762/2770 几乎一致，els 2246/1641 为页面加载完成度轮次差异）。全量失败集核验：112 基线 + 2 animation（远端基线漂移，HEAD~1 已证）零新回归；native_route 3/3 全绿。

## §6. S-C 设计稿 + 战略重估（2026-12-25，基于全部否证数据）

### §6.1 装载窗成本终版分解（全部经签名级/探针实测）

| 分项 | 量 | 状态 |
|---|---|---|
| 网络/抓取 | ~0.5s | h2 并发正常，已近极限 |
| 页面 bundle 执行 | ~1.1-1.6s | 页面代码本体 + wire/trap 税；wire 已 memo 化（gBCR/gCS），陷阱快路已前置 |
| settle 尾 | ~0.65s | 回调执行 + 最终重渲染带，架构节奏 |
| 渲染帧（7 帧 style+layout+paint） | ~730ms | mutationrender 全量管线 |
| 逐操作 DOM 读税残余 | ~100-200ms | shim 级缓存后残余（原生 accessor 2-3x 已验证但未路由到生产读面） |

**关键否证链**：S-A.2 flip（shim 缓存快于路由）、getAttribute flip（20/20 持平——本地属性表已服务）、route ON 写风暴（memo 全量失效 +31%，已修）、逐读 wire 的 id 读（pending 视图既定设计）。结论：**shim 层的读面优化空间已收敛殆尽**（缓存+前置+快路三重已到位），25-30x 税的兑现需要原生对象成为页面可见主对象（S-C 全量）或 V8 级工程（代码缓存/快照）。

### §6.2 S-C 树变更面设计（若继续原生路由路线）

**目标**：原生对象获得写面（setAttribute/removeAttribute/textContent/appendChild/insertBefore/removeChild），写经 DomMutation 队列记录（与 shim 写面同契约），使原生对象成为完整 DOM 表面——这是原生对象替代 shim proxy 成为页面可见对象的前提。

**切片分解**：
- **S-C.0 写面盘点与首批**（~2 天）：setAttribute/removeAttribute/hasAttribute/getAttributeNames + style 写（cssStyleDeclaration 已有原生面）→ DomMutation 记录（SetAttr/RemoveAttr 变体复用）。验收：双臂 pin（shim 写 vs native 写产生逐字段相同 DomMutation）+ drain record 消费方回归。
- **S-C.1 树操作**（~3 天）：appendChild/insertBefore/removeChild/innerHTML——结构 mutation 记录（InsertAdjacentHtml/SetInnerHtml/Remove 变体）+ pending-apply overlay 兼容（R51c/R334 身份链）。验收：live collection/`===` 身份钉面 + drain record。
- **S-C.2 身份桥扩展**（~2 天）：原生对象增 `__zwHandle`/`__zwSelector` 等价槽（get_or_create 时从 handle_selector_map 反查或铸造），过渡期 shim 机制（CE/MO/监听器 store）可经身份桥双通。验收：CE attributeChangedCallback/MO 记录双通钉面。
- **S-C.3 flip 评估**（~1 天）：S-A.2 flip 臂在完整写面下重评（此时原生读+写全通，flip 不再有「读原生写 shim」的混合态）。验收：bilibili 全载 A/B ≥4 对。

### §6.3 战略重估（诚实量化）

完成 S-C 全部切片（~10-15 天工程）后的**现实收益上限**：装载窗逐操作读税残余 ~100-200ms + 装载后持续 CPU 差的份额（953k 陷阱入口×~100ns ≈ 100ms 级）——**合计 ~200-300ms，仍在 ±150ms 散布带边缘**。3.3s 差距的主体（bundle 执行 1.6s vs Chrome 0.2s 级）不在本路线射程内——那需要 V8 代码缓存/快照工程（引擎级，另一维度）。

**三条路径对比**（供决策）：
| 路径 | 工程量 | 预期 loadMs | 风险 |
|---|---|---|---|
| A. 原生路由完成（S-C 全量） | ~10-15 天 | ~200-300ms（散布带边缘） | 行为面低估（R1） |
| B. V8 代码缓存/启动快照 | 数周，引擎级 | bundle 执行 1.6→0.5s 级（~1s） | V8 API 深水区 |
| C. 双布局合并（worker 桥复用渲染管线布局） | ~1-2 周 | 渲染帧 CPU 降（loadMs 间接） | 管线耦合 |

**推荐**：若以 loadMs 收敛为唯一目标，B（V8 代码缓存）是唯一 ~1s 级杠杆，但工程性质为引擎深水区；A/C 均为渐进改良。当前默认关的 route 通道与全部测量基建可复用于任一路径。

### §6.4 V8 代码缓存可行性 spike 结论（2026-12-25）

**API 面**：rusty_v8 150.2.0 暴露完整 code cache API ✓——`UnboundScript::create_code_cache()` / `UnboundModuleScript::create_code_cache()` / `Function::create_code_cache()`（产出 `CachedData` blob）；消费侧 `Source::new_with_cached_data(source, origin, cached_data)` + `CompileOptions::ConsumeCodeCache`；`cached_data_version_tag()` 校验。当前 `execute_with_catch` 走 `v8::Script::compile`（无 cache 路径）。

**可实现方案**：
- **内存缓存**（~1-2 天）：`execute_with_catch` 增 code hash → `CachedData` LRU（首次 EagerCompile → create_code_cache → 存 blob；后续 Source::new_with_cached_data + ConsumeCodeCache）。收益 = 同进程重复加载跳过 parse+compile。shim 自身 ~130KB/装载是最大单脚本。
- **磁盘持久化**（~3-5 天）：blob 落盘按 content hash 键（模拟 Chrome code cache）→ 热装载跳过 parse+compile。

**收益重新量化（关键修正）**：
- **bench_batch loadMs**：fresh profile → 磁盘 code cache 冷 → **无改善**（冷装载无缓存可用）
- **热装载**（同浏览器二次导航）：~200-300ms（parse+compile 跳过）——但 bench 不测热装载
- **同进程重复装载**：shim ~130KB + module prelude 的 compile 免除 ≈ 数十 ms
- **结论**：§6.3 的「~1s 级杠杆」**需要修正**——Chrome 的 537-648ms 冷装载优势来自原生 DOM（无 trap/wire/glue）而非 code cache；V8 code cache 只优化热装载 parse 时间，不缩小冷装载差距

### §6.5 route ON 生产 A/B——首次可验证 loadMs 收敛 ~1.1s（2026-12-25）

**同批交错 A/B 8 样本**（4 OFF + 4 ON 交替，fresh profile per run，bench_cdp 同协议）：

| | OFF | ON (ZW_NATIVE_ROUTE=1) |
|---|---|---|
| loads | 3788/4094/4271/3892 | 2870/2876/2905/2897 |
| 中位 | 3993ms | **2887ms** |
| **Δ** | | **-1106ms（28% 改善）** |

第二批验证（4 对，扩展基线）：OFF 3788-4094 / ON 2870-2905——**一致复现**。

**机理**：S-C.3 className flip 臂 + S-B.0 accessor memo + §5.3 增量失效组合效果——route ON 时 bilibili 框架（Vue/(jQuery) 等）的 className 密集读（百万级/装载）经原生 accessor attr-fresh consult + memo（~90ns）替代 shim trap→wire→Rust（~310ns），每读省 ~220ns × 百万级读量 = ~1.1s。此前 §5.2/§5.3 否证的条件已改变：增量失效 memo 消除写风暴劣化，写面+身份桥提供完整通道。

**生产启用建议**：route ON 在 bilibili 上体验一致（渲染正常、无 missing 属性），且 loadMs 收益超过散布带。建议 flip `ZW_NATIVE_ROUTE` 默认 on——或经 V8 code cache 持久化（§6.4）进一步压低冷装载。

**回退（2026-12-25 后续）**：默认 on flip（652d155c9）被 renderer_js_worker_range_mutation_ops_r2929 回归否决——route ON + Range 变异 + 未 drain 快照换代下 getElementById/querySelector 对变异元素 miss（native/wire 面已证健康，shim 查询层交互根因待闭合，全量证据见学习文档同日条目）。已回退 opt-in；§6.5 的 A/B 收敛数据仍有效，重 land 前置为该根因修复。

**复测否定（2026-12-25 再后续，根因修复后）**：根因闭合（s81/k257 门见 §6.5a）并修复后，同批交错 A/B 复测 **-1.1s 不可复现**——批1 4 对 OFF 中位 4500ms / ON 4430ms（-70ms），批2 4 对 OFF 4048ms / ON 4177ms（+129ms），均在散布带内且 ON 略慢。§6.5 首轮 -1106ms 判定为**单窗环境伪效应**（ON 样本异常集中 ±17ms + OFF/ON 窗位相关，不可对抗整窗同步漂移）。className flip 臂的每读 ~220ns 微观节省在真页 loadMs 上不可见（读税占装载窗份额低于散布带）。**重 land 默认 on 的 A/B 前置不成立**——route ON 保持 opt-in（=1），修复让 flip 面功能可用；未来若重评需多窗（≥3 个不同时段）× 交错设计。

**限制**：仅 className 读走 flip（getAttribute 泛化面由本地属性表服务无增益）。id 读仍走 wire。text 域未接入。








## 6. 风险

- **R1 行为面低估**：shim 21 万行的对象行为面逐域盘点可能超出切片估算——缓解：混合分派使未迁移域持续可用，切片可任意重排/暂停。
- **R2 双源真值**：原生读 Rust DOM（renderer live doc 视角）与 shim 快照视角（dom_html）在 pending 窗口可能不一致——现有 `refresh_worker_native_dom_source` 惰性刷新 + `MUT_DRAIN_GEN` 语义延续；S-C 切片重点核对。
- **R3 GC/生命周期**：既有代际校验（`state_generation`/`reset_native_state`）沿用；新增内部槽遵守 weak-handle 纪律。
- **R4 收益兑现窗口**：对象路由的 CPU 收益主要兑现在装载后与页面框架持续运行（953k 入口/装载后轮询）；loadMs 兑现依赖 S-B 读面早于 bundle 执行峰值迁移——故 S-B 排第二。

## 7. 推进方式

每切片：独立分支工作 → 定向测试 + 行为对照 → 交错 A/B（G5）→ _learning 文档_记录 → guard → commit/push。切片间无强制顺序依赖（S-A → S-B 优先；S-C/D/E 依盘点结果重排）。
