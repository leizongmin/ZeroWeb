# Bundle 串行执行链 RFC（立项请求）

状态：立项请求（待拍板） | 日期：2026-12-26 | 前置归因：learnings 2026-12-24 bilibili 卷（归因链完整）

## 问题

bilibili 装载窗 load 窗 ~3.9s 的最大单块 = **页面 bundle 串行执行链 ~1.6s**：3MB+ 页面 JS 在 ZW 的 V8 + DOM shim 胶水层上执行，每 DOM 访问经 JS trap → FFI → Rust 处理 → 返回的 round-trip 累积。

## 成本模型（实测数据链）

| 分量 | 实测 | 来源 |
|---|---|---|
| wire 调用总量 | 225,511 次/load（3.0s CPU） | ZW_WIRE_TIMING 全量普查 |
| V8 线程内 JS 执行 | 22.1%（tick 普查） | V8 tick profiler |
| 共享库（wire 服务/布局/渲染 rust） | 70.4%（其中 zero-renderer rust 70%） | tick 共享库归属 |
| ntdll（syscall/分配） | 16.8% | 同上 |
| 主线程 CPU（load 窗） | +3.5s（tid21528） | 线程级差分 |
| **每类调用 top** | parent 71k/2.7µs、get_attr ~58k、get_ns 25k、gBCR batch 52×20ms | 分类普查 |
| Chrome 同 bundle 对照 | 总 680ms（同 DOM 量） | 同口径多窗 |

## 已排除的方向（实证归档）

- V8 code cache：只优化热装载，冷装载杠杆不成立（§6.4 spike）
- JHD flip 直读：loadMs null（-36ms 同批对照）——FFI round-trip 非主因
- wire 批量组包：序列化直击 0.2%
- html5ever 增量解析：解析实测仅 22ms/load（探针否定 0.9s 归因）
- impl-010 键级跳过：已落地（match 残差 -50% 判定量，-113ms/次级联）

## 剩余候选方向（RFC 主体）

1. **shim 层调用减量**（行为改动·中风险）：parent/get_attr 类纯读在 shim JS 侧缓存 + mutation 时失效——71k parent × 缓存命中替代 = wire 调用 -30%~-50%。验证面 = WPT DOM 语义全量。
2. **批量读 API**（行为改动·中风险）：shim 批量预取元素快照（一次 FFI 取 N 属性），页面按批消费——round-trip 数量级压缩。需页面适配层（shim 内透明批量窗口）。
3. **StyleSystem match 残差**（impl-010 后续）：univ_hinted 键级跳过已落地，剩余 = 候选构建（cand_build 76% 内 probe/sort 细分）压缩。

## 附：origin/main 当前全量 lib 回归清单（干净副本实测，2026-12-26）

ZeroWeb-2 干净副本（origin/main `f5f5d5317+`，无混合态）实测：4866 passed / **132 failed**——相对既有 116 基线（污染树实测值）**新增 17 项**，全部落在协作者重构批次的语义域（form_owner/named_access/xpath/document_title/mathfn/is_connected 等）。清单供该会话修复核查：

```
js_dom_bridge::computed_style::k239_transform_matrix_gcs_tests::nonfinite_angle_clamps_to_zero_and_pct_translate_zero
js_dom_bridge::tests::form_owner_attribute_does_not_fall_back_to_ancestor
js_dom_bridge::tests::mathfn_k304_eof_write_face_balance_pins
js_dom_bridge::tests::named_access_doc_tree_root_head_mount_s44
js_dom_bridge::tests::named_access_live_collection_tree_order_attr_join_s42
js_dom_bridge::tests::test_dispatch_clears_stop_flags_for_redispatch_r146
js_dom_bridge::tests::test_document_evaluate_xpath_edges_r2990
js_dom_bridge::tests::test_document_evaluate_xpath_r2981
js_dom_bridge::tests::test_document_metadata_r2800
js_dom_bridge::tests::test_document_title_setter_writeback_r3035
js_dom_bridge::tests::test_input_form_owner_r2841
js_dom_bridge::tests::test_node_is_connected_and_has_child_nodes_r2922
js_dom_bridge::tests::test_parsed_characterdata_node_mutable_methods_pb3
js_dom_bridge::tests::test_r5380_option_text_setter_text_isconnected_datalist_options
js_dom_bridge::tests::test_range_cbp_how_constants_direction_r204
js_dom_bridge::tests::test_xpath_detached_doc_and_ns_r5441
```

（另消失 1 项 = 旧污染基线的假通过。）**注意**：116 旧基线本身实测于并发写污染树——纯净基线从未建立；132 = 首个干净副本实测值。

## 附：批量回调完整设计（窗口打开后实装，2026-12-26 定稿）

**回调 1：`__zw_find_ancestor_with_attr(sel, attr, max_depth)` → 祖先身份串**

- 覆盖位点：part01.js:3834（popovertarget）/ :4153（commandfor）
- 逻辑：复用 `__zw_parent` + `__zw_has_attr_lw` 的既有机制（with_query_view_doc 视图 doc + latest-wins 属性读），逐层走查+属性判定**全部在 Rust 侧一次往返完成**，命中返回祖先身份、未命中返回空串
- shim 切换：三走查循环整体替换为 `cur = __zw_find_ancestor_with_attr(sel, 'popovertarget', 64) || ''`（typeof 守卫）
- 预估：两位点的 parent+has_attr 调用（约 71k parent 中的走查份额 + has_attr 走查份额）→ 每走查 1 次 round-trip

**回调 2：`__zw_ancestor_visibility_check(sel, check_opacity, max_depth)` → '1'/'0'**

- 覆盖位点：part01.js:5022（可见性链检查）
- 逻辑：复用 `__zw_get_computed_style` 的 style system 管线（视图 doc + compute_styles），逐层判 display:none / opacity:0 **在 Rust 侧一次往返完成**，返回整体可见性
- shim 切换：5022 走查循环替换为单调用（typeof 守卫）
- 预估：该位点的 parent+gCS 双调用份额（gCS 总量 26k 中的走查部分）→ 每走查 1 次 round-trip

**共同前置**：两类回调共用 with_query_view_doc 视图 doc 入口（与 __zw_parent 同构，低集成风险）；计数经 rect_timing 静态量（ZW_RECT_TIMING 文件面）。**验收三面**：全量 lib 116 失败集对比（污染态基线——纯净基线为 132，见上方回归清单）+ 真页 elements ~1800 快照 + 同探针差分（parent_site/parent 调用计数下降幅度）。

## 附：71k parent 调用的 shim 位点语义识别（2026-12-26，无行为改动数据细化）

shim 内 `cur = __zw_parent(cur)` 逐层祖先走查共三处（part01.js:3834/4153/5022），语义分别为：

1. **popovertarget 祖先查**（R3073 popoverTargetElement）：事件目标向上找含 `popovertarget` 属性的祖先（含自身），命中即断、未命中走至根。
2. **commandfor 祖先查**（invoker commands R4400）：同构走查找 `commandfor` 属性祖先。
3. **可见性链检查**（每层 `__zw_get_computed_style(cur, 'display'/'opacity')` + CV 状态门）：逐层判断祖先可见性，未命中走至根——**此位点每层同时产生 parent + gCS 两类 wire 调用**。

三者共用「逐层 wire round-trip」模式；71k parent ÷ ~20 层/走查 ≈ 3.5k 次走查/装载窗。**批量祖先快照 API**（一次 round-trip 返回整条祖先链的身份串 + 可见性态）可同时覆盖三个位点——路径 2（批量读 API）的具体化设计输入。位点级精确归因（哪个位点贡献最多走查）需 shim 侧 per-site 计数（part01.js 当前为协作者活跃 WIP，待冲突窗口）。

## 请求

三方向均为行为改动（WPT 语义风险），非快手术。**批准任一方向立项** → 按双验收面（全量 lib 失败集 + 真页 elements）+ WPT 语义全量推进；**暂缓** → 阶段 3 以当前状态收敛归档（loadMs 5475-5939 带内，impl-010 -113ms/次级联已落地）。
