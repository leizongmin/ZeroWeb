---
date: 2026-12-24
modules: zero-engine, engine/js-dom-shim, engine/js-dom-bridge
---

# bilibili 图片位图链与 DOM 属性读热路径：尺寸解码延迟位图物化、共享 Proxy handler 与全量样式缓存

## 问题描述

bilibili 首页在 ZeroBrowser 中 `load` 仍在 8–12 秒区间（Chrome 同轮约 0.6–2.2 秒）。加载期的主要耗时分散在三处：

- 图片 settle 回调里 `decodeImageBitmap` 为每张 976×550 图片生成约 10MB 的 RGBA 十进制 wire，并跨 V8 边界复制；但 `<img>` 装载阶段只读取 `width` / `height`。
- 页面脚本加载阶段存在约 700 万次 proxy 属性读，其中约 450 万次是 `__zwHandle`、`__zwSelector`、`__zwIsText`、`__zwChildIndex` 等 shim 内部键；其余大量读集中在 `nodeType`、`tagName`、`localName`、`namespaceURI` 与下划线 expando。
- 每次读取 computed style 都会重建 runner modal/popover 状态向量并比较；即使状态没有变化也会覆盖 slot 中的 `Vec`。

## 根因

- `decodeImageBitmap` 与 `<img>` 装载共用同一个完整像素编码出口。图片 `settle` 之后把完整 wire 写入 `__zwImgWireByUrl5277`，导致每张图片在 JS 堆中长期保留数 MB 字符串。
- `encode_image_wire`、`encode_body_bytes` 逐字节调用 `to_string()`；JS 侧 `_zwDecodeBytesPrefix` 用 `split(',')` 加 `parseInt` 解析数十万 token，Blob 转 data URI 逐字符拼接。
- 每次 `_makeProxy` 都新建一个包含十余个闭包的 handler 对象；get trap 在每个属性名上都要顺序经过内部键、memo、收养、原型与 DOM 分支。
- `apply_runner_modal_state` 和 `apply_runner_popover_showing_state` 每次都从 slot 克隆已有 `Vec`，即使新旧集合一致。

## 解决方案

- 新增 host `decodeImageBitmapMeta`，只返回 `width:height`。`<img>` 装载时 `ImageBitmap` 持有 `__zwlazy:<dataURI>`，真正被画布消费时再由统一物化 helper 调 `decodeImageBitmap` 并回填。
- 所有位图消费入口都经由物化 helper：`drawImage`、`createPattern`、`createImageBitmap(bitmap)`、`structuredClone`、WebCodecs `VideoFrame` 读取以及 frame `<img>` 缓存。惰性 wire 不会直接传给 host。`__zwlazy:` 只包含不可变源 data URI，因此延迟解码不改变像素快照语义。
- `encode_image_wire` 与 `encode_body_bytes` 预分配容量并手写十进制输出；`_zwDecodeBytesPrefix` 改为单遍计数加单遍解析；Blob 转 binary string 按 8192 字节分块并调用 `String.fromCharCode.apply`。
- Proxy handler 陷阱函数提升到共享原型，每个 handler 只保存 `sel` / `handle` / `key` / `proxy` 与收养缓存状态。get trap 顶部直答内部键与 `nodeType`，在 custom element registry 为空时提前读下划线 expando，并为 `tagName` / `localName` / `namespaceURI` / `ownerDocument` / `parentNode` / `parentElement` / `childNodes` 增加前置分支。
- computed style 的 modal/popover 状态在集合未变时只更新代际键，不再克隆和覆盖 `Vec`。
- `zero-script-sandbox::es_module` 内的模块注册表与图遍历集合改用 `hashbrown` 默认快速哈希，避免每次模块解析对 URL 做 SipHash；`__zw_stamp_parser_scripts` 额外保存 idx→sel 与 sel→element 索引，`__zw_set_current_script` 的解析期脚本直接命中索引，动态或未命中情形保留旧的 live 列表回落。
- get trap 的内部键与 `nodeType` 分支先于 handler 的 `sel` / `handle` / `key` / `proxy` 槽读取；`SimpleSelector::matches` 在 ASCII 大小写无关比较前增加精确 tag 相等快路径；容器条件求值将整树 unknown 守卫移到入口一次，内部 And/Or/Named 递归不再重复扫描条件树。
- pending 视图 rect 只需要布局矩形：新增 `fill_layout_rect_snapshot_from_root` 直接从 `LayoutBox` 填 rect 表与 SVG 形状覆盖，8 处热路径不再先构建完整 `HitTestCache`（节点/父子/hidden/pointer-events 表与 layout 根 clone）。
- handle 视图槽保存 `sheets` / `scopes`：同基座、同 CSS 源且仅追加非结构样式 mutation（attr/style/text/focus/create 等）时，剥离旧伪元素替身及其 styles 条目后调用 `compute_styles_incremental`，避免每次 pending rect/gCS 都全文档级联；结构/样式表/shadow 或未知变体回落 `compute_styles_for_doc_full`。
- `_namedSnapshot` 先用已缓存的 tag/localName 过滤五类可命名元素（embed/form/iframe/img/object）再读 name/id，避免对 div/span/a 等绝大多数元素走 `getAttribute` 的 proxy trap 与宿主读；`CanvasRegistry` 的 context/gradient/path/cache 表及 style-system matcher 的规则桶/祖先摘要集合改用 `hashbrown` 默认哈希，去掉逐次 SipHash 成本。

## 验证

- `cargo fmt --all -- --check`、`git diff --check` 通过。
- `test_lazy_image_bitmap_materializes_on_consume` 覆盖惰性位图在 `drawImage`、`createPattern`、`createImageBitmap` 克隆和 `structuredClone` 四种消费面的像素与回填行为。
- 定向测试通过：`test_canvas_create_image_bitmap*`（5 项）、`test_canvas_ctx2d_pattern_r3085`、`test_m3_imagebitmap_faces`、`fetch_bridge::tests`（12 项）、`test_computed_style_cache_reuse_composition`、`test_get_computed_style_cache_invalidation`、`img_inflight_fetch_coalesces_same_url_r5277`、`es_module::tests`（149 项）、`test_document_current_script_classic_r3258`、`test_document_current_script_module_null_r3258`、`s10k20` 4 项、`zero-style-system` container 过滤测试 152 项、`zero-dom` query 过滤测试 151 项、`test_s42*` 7 项、`test_g1b_handle_used_echo`、`test_k180_fold_pair_domain_gates`。最新一轮 bilibili 3 次有效 fresh profile `loadMs` 为 6944 / 7334 / 7371（中位数约 7.3 秒，`doc 164KB`、`elements 1391–1630`；较上一轮中位数约 9.5 秒下降约 1.2 秒）；Chrome 同轮参考仍为约 0.6–2.2 秒，继续收敛主线程脚本与 pending 布局。
- bilibili 同轮 fresh profile（3 次有效页面，`doc >= 100KB` 且 `pinia === 'object'`）：`loadMs` 8219 / 11833 / 11799，`dclMs` 690 / 1043 / 1069，请求数 137 / 146 / 161；同轮 Chrome 159 四次 `loadMs` 2230 / 954 / 577 / 709（`doc ~34KB`）。当前首屏仍主要卡在文档脚本执行到首次业务 fetch 之间的主线程同步阶段（约 8–13 秒后才发起业务请求），图片下载本身只占约 4 秒且与 `load` 并发。
- 未决：多条脚本在初始文档脚本加载后 8–13 秒才发起后续 chunk 请求；下一步需要拆分该同步区间的脚本执行、样式重算与布局成本，并做同条件 A/B 对照。

## 追加：2026-12-24 下划线探针快失配、叶子种类缓存与 gOPD 降本

- 属性读采样（临时计数，已移除）显示 4.325M 次 get 中内部键占 3.49M（`__zwHandle` 1.57M、`__zwSelector` 1.31M、`nodeType` 467k、`__zwIsText` 140k），正文 miss 744k；其中 `__zwMatRef` 252k、`__zwSig3k` 138k 是元素循环里的缺失 expando 探针，旧路径要顺序穿过整套 get body，再在末尾对原型链逐层 `getOwnPropertyDescriptor` 才返 `undefined`。
- get trap wrapper 在 CE registry 为空且 expando 自身无该键时，对 `__*` / `_zw*` 命名空间的缺失键直接返 `undefined`；排除 `Object.prototype` 的 `__proto__` / `__defineGetter__` 等 5 个遗留键，并以 handler 上的 `_zwTOwn`（defineProperty trap 登记 target 自有键）和 `_zwUserProto` 兜底，保留用户原型行为。
- 每个 handler 惰性缓存叶子种类位掩码 `_zwLeaf`（shadow/fragment/comment/text/PI），get body 与服务次数最多的 `nodeType` 共用，替换每次读 5 张 handle 表查询。
- gOPD trap 用 `_zwNonCfg` 跟踪 target 非配置自有键，普通键跳过 `Object.getOwnPropertyDescriptor(_t, prop)` 原生调用；FORM/SELECT 分支只算一次 `_zwTagFast`。
- 定向测试通过：`test_expando_enumeration_r3046`、`test_expando_non_primitive_properties_r3042`、`test_expando_primitive_properties_r3069`、`test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_create_document_fragment_e2e`、`test_live_childnodes_r140`、`test_parent_node_nested_e2e`、`test_document_parent_node_read_getters`、`test_prefix_and_get_elements_by_tag_name_ns_r12`、`test_node_is_connected_and_has_child_nodes_r2922`。
- 新增 bilibili 3 次有效 fresh profile `loadMs`：6657 / 6664 / 6405（中位数约 6.66 秒，`doc 165KB`、`elements 1311–1710`、156–176 请求），较上一轮中位数约 7.40 秒下降约 0.74 秒。

## 追加：内部键读归因、集合去重与命名查找缓存

- 用临时栈采样（已移除）对 `__zwHandle` / `__zwSelector` 约 570 万次 proxy 读归因：排序比较器 `_zwDocPosCmp` 每次比较重爬祖先链与子表；`getElementsByTagName` 的 `_zwMakeCollection` 对每个 pending 候选 × 全部 `els` 重读 `__zwHandle`/`__zwSelector`；`_parentNodeFor` R155 sweep 经 `_k94proxy` 读内部键；`_zwPendingDeepFind` 对 pending 根重复调 `_zwMutationInDoc` → 宿主 `__zw_contains`。
- 持久 handle 权威 tag 章 `_zwHandleTagFinal`：仅存宿主 `__zw_get_tag_handle` / R100 命中的正值，sel+handle 同体时 sel 宿主 miss 后也先查该章与 `_zwHandleCreateTag`，避免 gOPD 等路径重复宿主往返；负缓存仍走每 epoch 清空的 `_zwP39HandleSeen`。
- `_zwMakeCollection` 并入去重改为一次性构建 `Set`（`_zwCollNodeKey` 抽 handle/matRef/sel 键），替代 O(N×M) 键重读；`_zwK242ResortProxies` 在单次排序内缓存 sel/祖先链/父→子索引，比较器不再逐次读 proxy 与 `_childList`；`_k94proxy` 对 `_` 前缀内部键顶部直返 `t[p]`。
- `_zwMutationInDoc` 支持调用方传局部 `Map` 缓存同批 sel 的 in-doc 结果，`_zwPendingDeepFind`、`_zwMakeCollection`、`_zwDocAllElements` 与 `_zwPendingNodeInDoc` 链传递；同一次同步查询内不重复问宿主。
- document 命名查找 `_namedSnapshot` 改为按 `__zw_dom_view_stamp` + apply 代际 + `_zwPAGen` + removed 长度缓存五类可命名元素及其 name/id/树内状态，document 属性 miss 不再每次遍历全部元素读 tagName/getAttribute。
- 定向测试通过：`test_expando_*`（3 项）、`test_htmlcollection_indexed_named_props_r43`、`test_htmlcollection_nameditem_empty_and_children_is_htmlcollection_r38`、`test_htmlcollection_proxy_semantics_r50`、`test_htmlcollection_nodelist_item_nameditem_r3033`、`test_get_elements_by_tag_name_family_r120`、`test_live_childnodes_r140`、`test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_document_parent_node_read_getters`、`test_parent_node_nested_e2e`、`test_prefix_and_get_elements_by_tag_name_ns_r12`、`test_node_is_connected_and_has_child_nodes_r2922`。
- bilibili 探针（9 秒窗口）对比：`__zw_get_tag_handle` 由 10.9 万次降至约 3.2 万次，`__zw_get_tag` 由 5.4 万降至约 1.8 万，`__zw_contains` 由 17.2 万/23 万降至约 2.7 万，`__zw_parent` 由 5.8 万降至约 2.0 万。最新 3 次有效 fresh profile `loadMs`：6788 / 6691 / 6572（中位数约 6.69 秒，`elements 1770–2660`）。
- 进一步把 `tagName` / `localName` / `namespaceURI` 抽成 `_zwFastTagNameOf` / `_zwFastLocalNameOf` / `_zwFastNamespaceURIOf`，get wrapper 在 CE registry 为空时直接返回（跳过 memo 查表、动态标记栈、try/finally 与 body 前导分支）；`childNodes` 的 `_zwLiveNLCache` 命中路径同样前移到 wrapper。对应定向测试通过（`test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_live_childnodes_r140`、`test_prefix_and_get_elements_by_tag_name_ns_r12`、`test_create_document_fragment_e2e`、`test_parent_node_nested_e2e`、`test_document_parent_node_read_getters`、`test_expando_*`）；该轮 bilibili fresh profile 受页面变体/网络波动影响为 6577 / 10037 / 8101 ms。
- 探针对 `__zw_get_tag_handle` 采样发现 11.6 万次调用中 99% 返回空串（大量 handle 的宿主侧 tag 不可查），且 P39 epoch 每次 pending 记账都清空 `_zwTagSeenFast` 导致同一 handle 被反复打宿主。改为按 apply 代际持久缓存 handle-keyed tag（含 fallback 结果，apply 换代清空），并在 `_realTag` 内对宿主空结果记 apply 代际 miss 集合；探针显示 `__zw_get_tag_handle` 由 11.6 万降至约 1070 次。
- `_zwPendingDeepFind` 的 `_zwPendingNodeInDoc` 根判定按 P39 epoch 对象挂 `Map` 复用（同一同步查询/同 epoch 重查同一根节点不再问宿主 `__zw_contains`）。
- 对应定向测试通过：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_get_elements_by_tag_name_family_r120`、`test_live_childnodes_r140`、`test_htmlcollection_proxy_semantics_r50`、`test_htmlcollection_indexed_named_props_r43`、`test_expando_*`；bilibili 3 次有效 fresh profile `loadMs` 为 7400 / 6722 / 6862（中位数约 6.86 秒）。

## 追加：非 HTML ns 元素 tagName/localName 原始 tag 缓存

- 探针 `__zw_get_tag` 2.74 万次中约 2.1 万次来自 `_zwFilterByTagNameNS` 读取 SVG `svg`/`path` 元素的 `tagName`：`_zwFastTagNameOf`/`_zwFastLocalNameOf` 在 `_zwSelNs` 非空（非 HTML ns）时直调 `__zw_get_tag`，绕过已批量灌注的原始 tag 表和 P39 epoch 章。新增 `_zwForeignTagRawOf`：先查新鲜的 `_zwTagCache`（与 `_zwSelNsCache` 同源同印章的宿主原值），再查 epoch 级 `_zwP39TagSeen`，miss 才问宿主并回填 epoch 章；`_zwFastLocalNameOf` 的 foreign 分支前移到 `_zwTagFast` 之前，避免一次多余宿主读。
- 定向测试 `test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_prefix_and_get_elements_by_tag_name_ns_r12`、`test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_get_elements_by_tag_name_family_r120`、`test_live_childnodes_r140` 均通过；`node target\assemble_shim.cjs` + `node --check target\shim_check.js` 通过。
- 探针对比（12 秒窗）：`__zw_get_tag` 由 27,390 降至 8,028，其中 `svg` 8,123→16、`path` 12,976→0；`__zw_get_tag_handle` 约 1,070→1,202（同量级）。
- 最新 bilibili 3 次有效 fresh profile `loadMs` 为 11128 / 9668 / 6843 ms（中位数 9668，页面变体/网络波动仍大；`els` 1246/1719/2032），本轮减少 1.9 万次宿主回调，后续继续压低 pending 视图全量级联。

## 追加：handle 视图 pending 增量更新覆盖句柄与结构变体

- 临时诊断（`ZW_VIEWDIAG`，已移除）显示 bilibili 装载期 handle 视图槽每代 `ensure_handle_view_slot_from` 6–10 次、每次 80–240ms，样式段 70–130ms；pending 批次几乎全部含 `StyleFlushBarrier`、`SetAttrOnHandle`/`SetStyleOnHandle`/`SetTextOnHandle`、`CreateElement(NS)`/`CreateTextNode`/`AppendChildByHandle`/`InsertBeforeByHandleHandle`/`InsertChildAt`，旧 `collect_handle_view_changes` 只认选择器域样式写，遇到这些变体一律返回 `None` 走全量级联（`StyleFlushBarrier` 单条就让整批退化）。
- 扩展 `collect_handle_view_changes` 为两阶段计划：pre-apply 在旧视图 doc 解析样式/属性/文本目标、结构变更的父节点、旧父节点、被移除子树（剔除 `style`/`meta` 子树并返回全量 `removed` id）；接受 `StyleFlushBarrier`、`BindHandleByPath`/`BindHandleToSel` 为无样式影响的 no-op，保留 shadow/样式表/未支持变体整批回退。apply 后 `finalize_handle_view_changes` 经持久 `nodes` 表解析新建句柄、扫描新插入子树是否含 `style`/`meta`、过滤已删/脱树节点并按祖先关系剪掉被祖先子树覆盖的变更点；增量计算前从 `styles` 剔除 removed id。
- 定向测试通过：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_incremental_matches_full_compute`、`test_generation_cache_incremental_attr_selector_restyle`、`test_computed_style_cache_reuse_composition`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`test_get_computed_style_per_selector_cache_drain_collision`；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 诊断（`ZW_VIEWDIAG`，已移除）确认链式批次进入增量路径（`chained=true inc=true`），但新增/移动挂到大容器（如 `#app`/`body`）时父节点子树仍等价全量重算（约 48–118ms），`build`（apply 重放）约 32–43ms；这些是后续继续拆分的目标。
- 最终 3 次有效 fresh profile bilibili `loadMs` 为 7001 / 6455 / 6263 ms（中位数 6455ms；`els` 2702/2836/2235，`imgs` 50/55/39），较上一轮中位数约 6.86 秒继续下降约 0.4 秒。

## 追加：增量样式通道缓存样式表派生分析

- 诊断显示链式增量路径 `comp` 在单节点变更时仍约 48ms：`compute_styles_incremental` 每次重建 `@property`/`@font-feature-values`/`@function` 注册表、伪元素/缓存安全旗标扫描、规则分桶 `@media` 命中索引，并对全文档重建祖先链摘要；样式表集在这些链式代际间不变。
- `StyleSystem` 新增 `compute_styles_incremental_cached` 与 `invalidate_incremental_sheet_cache`：按 `(stylesheets slice ptr/len, context_version, 失效序号)` 缓存规则索引、伪元素/缓存安全旗标、synthetic 伪元素键与 at-rule 注册表（最多保留 2 条目，避免选择器槽/handle 视图槽交替抖动）。缓存未命中时注册表代数递增，命中时保持代数以继续复用 gather 组合缓存；`compute_styles`/`compute_styles_with_shadow` 及样式表重建点（`finish_generation_update` 的 sheets 脏分支）负责作废，失效序号防指针复用假命中。非缓存公开入口保持旧行为并在入口清缓存。
- 定向测试通过：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_incremental_matches_full_compute`、`test_computed_style_cache_reuse_composition`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`p113_persisted_sys_*`（3 项）、`zero-style-system` incremental 过滤（14 项）均通过。
- 3 次有效 fresh profile bilibili `loadMs` 为 6523 / 6571 / 6225 ms（中位数 6523ms；`els` 1348/1368/1423，`imgs` 27/28/29；页面内容规模与上一轮不同，跨轮比较仍受变体波动影响）。

## 追加：handle 视图槽经独立 drain 记录链跨代同步

- 探针显示 pending 视图的 `ensure_handle_view_slot_from` 在 drain 换代（`html`/`drain_gen` 变化）时仍全量 parse + 全量级联，单次 80–175ms；选择器槽的共享 `DRAIN_RECORDS` 会被先消费，handle 槽无法复用。
- 新增 `HANDLE_DRAIN_RECORDS`（与 `DRAIN_RECORDS` 在 `publish_gcs_drain_record` 同期入队同一 `Arc<GcsDrainRecord>`，容量 64，`clear_generation_cache` 同步清空）专供 handle 视图槽消费。槽在资源键一致、scopes 为空、`applied == 0` 且旧 html 可衔接记录链时，剥离合成伪元素后逐批按 `[prev_v..]`/全量重放 drain 记录并衔接当前 pending 队列；每批走 `collect_handle_view_changes`/`apply_dom_mutations_full`/`finalize_handle_view_changes` 增量收集（断链、未知变体、style/meta 子树、资源变化任一失败即退回全量）。
- 大量使用现有定向测试验证：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_drain_sync_*`、`test_generation_cache_drain_chain_*`、`test_generation_cache_stale_record_falls_back_full_parse`、`test_get_computed_style_per_selector_cache_drain_collision` 全部通过；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 3 次有效 fresh profile bilibili `loadMs` 为 6242 / 6506 / 6287 ms（中位数 6287ms；`els` 2704/1348/2301，`imgs` 53/27/42），较上一轮中位数约 6.52 秒继续下降约 0.24 秒。

## 追加：tagName/localName/namespaceURI 最终值按 epoch 缓存

- 热值 wrapper 旧实现每次读都要经 `_zwSelNs`（`_zwP39EpochSync` + 缓存章比较 + Map 查询）再转 `_zwTagFast`/`_zwForeignTagRawOf`，HTML 元素也重复走命名空间判定，`localName` 还逐字符重建小写串。
- 新增 `_zwTagNameSeenFast` / `_zwLocalNameSeenFast` / `_zwNamespaceSeenFast` 三个最终值表，与 `_zwTagSeenFast` 同生命周期：P39 epoch 变化、apply/reset 清空钩子和容量上限（10 万）统一在 `_zwTagSeenFastClear` 清空；读写以 `typeof __zw_get_tag === 'function'` 门控避免测试注册序钉死启发式值，收养文档坐标在场时关闭回落原链。
- 定向测试 `test_tag_name_real_not_div_heuristic`、`test_element_local_name_r11`、`test_create_element_ns_case_sensitive_and_namespace_uri_r18`、`test_prefix_and_get_elements_by_tag_name_ns_r12`、`test_get_elements_by_tag_name_family_r120`、`test_live_childnodes_r140`、`test_parent_node_nested_e2e`、`test_document_parent_node_read_getters`、`test_expando_enumeration_r3046`、`test_node_is_connected_and_has_child_nodes_r2922`、`test_s421_pending_handle_rect_*` 均通过；`node target\assemble_shim.cjs` + `node --check target\shim_check.js` 通过。
- 3 次有效 fresh profile bilibili `loadMs` 为 6861 / 6252 / 6225 ms（中位数 6252ms；`els` 1718/2203/1466，`imgs` 29/42/29），较上一轮中位数约 6.29 秒小幅下降，继续压低 pending 视图布局与宿主回调成本。

## 追加：renderer RectBridge pending 布局复用 handle 视图槽

- `apps/renderer/src/js_worker.rs` 的 gBCR 实际由 `RectBridge` 的 `__zw_getBoundingClientRect` 回调承载（后注册覆盖 `register_dom_callbacks` 默认版本）；其 pending 分支 `make_effective_dom_rect_handler` 每次代际变化都在选择器槽 `with_cached_document_styles_lazy` 走全量 parse+cascade + `LayoutEngine`/`HitTestCache` 填表。handle 突变被 `is_tree_mutation` 判为 tree-dirty，导致 bilibili 装载期 12 秒探针窗内约 25 次选择器槽全量重建（每次 65–170ms），gBCR 合计约 1.9s。
- 优化：pending 窗口先调用 `computed_style_cache::pending_view_selector_rect`（该函数改 `pub(crate)`），直接复用 handle 视图槽的增量/跨 drain 记录同步、样式表派生分析缓存、`HANDLE_RECT_CACHE` 与 `fill_layout_rect_snapshot_from_root`（与 gCS handle 通道同视图 doc/styles，避免重复 parse/cascade/layout）；返回 `None`（img/CV 排除等）时保留原有 `RECT_LAYOUT_CACHE` + 选择器槽布局兜底。`SetViewportHint` 同步 `set_pending_layout_viewport`，handler pending 入口也按 `rect_viewport` 同步，保证视图级联布局视口与 handler 同源。
- 定向测试通过：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`；renderer 过滤 `get_bounding_client_rect` 中 `real_rect`、`empty_snapshot_zero`、`handle_identity_create_element` 通过（`handle_identity_ambiguous_tag` 在 commit `95f997d69` 基线即以 `handle_map.len() == 2` 失败，非本轮引入）。
- 12 秒探针（els 2851→1711 变体不可直接横比）：gBCR 1917.6ms/1401 次→1352.6ms/672 次，body rect 639.1ms→23.1ms，selector rect 1302.7ms→795.5ms；`__zw_get_computed_style_by_handle` 960.0ms/45 次→410.6ms/18 次。bilibili 3 次有效 fresh profile `loadMs` 为 7209 / 6880 / 6916 ms（中位数 6916ms，`els` 1037/1232/1097；页面变体更小但网络/壳页波动更大）。

## 追加：结构追加/插入的增量级联收窄到新子树与末尾兄弟

- `StyleSystem` 新增 `structural_mutation_sensitivity`：扫描样式表选择器/声明，区分尾部结构敏感项（`:last-child`/`:only-child`、`:last-of-type`/`:only-of-type`）与必须保守重算父整树的项（`:nth-last-child`/`:nth-last-of-type`、`:has()`、`@container`/容器单位、tree-counting）；嵌套在 `:not`/`:is`/`:where`/`nth-*-of`/`:host` 的选择器递归扫描。
- handle 视图增量收集（`collect_handle_view_changes`）对 `AppendChild`/`AppendChildByHandle` 以及插入位置后只剩非元素的 `InsertBefore*`/`InsertChildAt` 走 append 优化：不再把父节点整棵子树加入 changed，只把新/游离子节点句柄延后为 changed 根，并按敏感度把旧末尾元素、旧末尾同类型元素加入 changed；已有连接子节点被移动、父为 style/meta、存在 force_parent 规则时保持原保守父整树重算。新节点子树仍扫描 style/meta，命中即整批回退全量。
- 验证：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_incremental_matches_full_compute`、`test_generation_cache_incremental_attr_selector_restyle`、`test_generation_cache_drain_sync_create_append`、`test_generation_cache_drain_sync_matches_full_compute`、`test_generation_cache_drain_chain_sync_multi_batch`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`p113_persisted_sys_*`（3 项）、`zero-style-system` incremental 14 项均通过；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 12 秒探针（els 1035→1098、imgs 16→17）：gBCR 1185.8ms/405 次→1016.3ms/407 次，`__zw_get_computed_style_by_handle` 426.2ms/9 次→235.6ms/9 次。bilibili 3 次有效 fresh profile `loadMs` 为 7479 / 7058 / 6938 ms（中位数 7058ms，`els` 2138/2142/1097；网络/页面变体波动大，继续以降 gBCR/gCS 宿主忙碌度为目标）。

## 追加：非元素子节点追加与文本节点改写的结构增量收窄

- `StructuralMutationSensitivity` 增加 `empty` 旗标（扫描 `:empty` 选择器）。handle 视图增量收集记录本批 `CreateTextNode`/`CreateComment`/`CreateProcessingInstruction` 句柄，并识别 `nodes` 中非元素节点；append 优化对文本/注释/PI 子节点不再把父节点加入 changed（不动元素兄弟序与元素布局样式，只有 `:empty`/force_parent 规则存在时回退父节点重算）。`SetTextOnHandle` 等非元素目标写同样仅在存在 `:empty`/force_parent 规则时重算父节点；父为 `style`/`meta` 仍整批回退全量。
- 验证：`test_s421_pending_handle_rect_*`、`test_s423_pending_*`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_drain_sync_create_append`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`p113_persisted_sys_*`（3 项）、`zero-style-system` incremental 14 项均通过；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 12 秒探针（els 1098→1035、imgs 17→16）：gBCR 1016.3ms/407 次→659.9ms/407 次；`__zw_get_computed_style_by_handle` 235.6ms→295.8ms/9 次（页面脚本相位差异）。bilibili 3 次有效 fresh profile `loadMs` 为 7505 / 7011 / 7010 ms（中位数 7011ms，`els` 1420/2068/2141；网络波动仍主导跨轮波动）。

## 追加：重复 reset 场景缓存 handle 视图基线样式

- `ensure_handle_view_slot_from` 在冷重建且 pending 仅为 `StyleFlushBarrier` 时，将 `(html, 外部 CSS/adopted/外链条目/shadow 条目 Arc, 视口, 全文档 computed styles, sheets)` 存入 `HANDLE_VIEW_BASE`；`clear_generation_cache` 同步清空。后续同 html/资源/视口的 reset 命中基线时直接 `parse_html`（NodeId 与基线确定性一致）+ 克隆基线 styles/sheets，再经 `collect/apply/finalize_handle_view_changes` 增量推进 pending（仅支持变体时）；无可增量变更则跳过样式重算，直接进入合成伪元素/固有尺寸收尾。
- 定向测试 `test_s421_pending_handle_rect_embed_geometry`、`test_s423_pending_selector_rect_write_read_geometry`、`test_g1b_handle_used_echo`、`test_get_computed_style_cache_invalidation`、`test_generation_cache_drain_sync_create_append`、`p113_persisted_sys_*`（3 项）通过；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 12 秒探针 m123→m124（els 1035→1669、gBCR 407→674 次）：单次 gBCR 约 1.62→1.12ms、gCS handle 单次约 32.9→28.0ms。bilibili 3 次有效 fresh profile `loadMs` 为 6868 / 6825 / 6848 ms（中位数 6848ms，`els` 1212/1212/1255，`imgs` 19/19/20，页面变体稳定但整体仍在 6.8s 左右）。

## 追加：selector gCS pending 窗口复用 handle 视图槽

- `computed_style_cache` 新增 `try_with_pending_view_styles`：在 `style_version > MUT_APPLIED_CURSOR` 的 pending 窗口调用 `ensure_handle_view_slot_from`，校验视图槽键（html/drain_gen/style_version/view_gen/applied 及 css/adopted/entries/shadow 条目）后直接把槽 `doc`/`styles` 交给 selector gCS `compute_lookup`；失配返回 `None` 回落原 `with_cached_document_styles_lazy`。selector gCS 的 pending miss 不再每次经选择器槽全量 parse+cascade，并与 handle gCS/gBCR 共享同一增量视图。
- 定向测试通过：`test_s421_pending_handle_rect_embed_geometry`、`test_s421_pending_handle_rect_pseudo_chain_replaces_synthetics`、`test_s423_pending_selector_rect_write_read_geometry`、`test_s423_pending_selector_rect_position_area_write`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_drain_sync_create_append`、`test_generation_cache_drain_sync_matches_full_compute`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`p113_persisted_sys_*`（3 项）；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 12 秒探针 m125（els 1098、imgs 17）：selector `__zw_get_computed_style` 2 次共 0.1ms（m124 4 次 4.2ms）；gBCR 405 次共 992.5ms（页面/网络相位波动）。bilibili 3 次有效 fresh profile `loadMs` 为 6737 / 6708 / 6789 ms（中位数 6737ms，`els` 1202/1255/1097，较上一轮约 6848ms 略降，仍处噪声带）。
- 装载期 CPU 归因：renderer 进程 12 秒窗消耗约 15.3s CPU（JS 线程约 95% 单核，renderer 其余线程约 20%），宿主 `__zw_*` 回调合计约 1.9s，其余为 V8/页面脚本与 shim JS 执行；`Page.loadEventFired` 延迟来自主线程持续执行 6 秒左右，后续继续拆 JS 热路径与 gBCR pending 单次成本。

## 追加：pending 视图 rect 表命中但无布局盒目标直接返回零矩形

- 临时诊断（写 `target/rectdiag.log`，已移除）显示 bilibili 装载期大批 gBCR 目标为 `display:none`/`display:contents` 等无布局盒节点：`ensure_handle_view_slot_from` 命中视图槽仅 0.00ms，但 `HANDLE_RECT_CACHE` 有效表内 `map.get(NodeId)` 为 `None`，旧逻辑据此再算整棵 `LayoutEngine` + `fill_layout_rect_snapshot_from_root`（每次 10–20ms）并最终仍回落零 rect；同一目标在固定 `style_version` 下反复重算（如卡片链接 div 24 次 494ms）。
- `pending_view_selector_rect` 将缓存判定与节点命中拆开：键全匹配的 `HANDLE_RECT_CACHE` 直接返回 `map.get(&key).copied().unwrap_or((0.0, 0.0, 0.0, 0.0))`，未命中才计算布局并在填表后缓存；返回 `Some` 零矩形与旧回落 `None`（shim 零 rect）等价，且保持 img/content-visibility:hidden 原有的回落排除语义。
- 新增 `test_effective_rect_handler_no_layout_box_returns_zero_without_recompute` 覆盖 `display:none`、`display:contents` 目标返回零矩形及其后代布局盒仍命中；`test_s421_pending_handle_rect_*`、`test_s423_pending_*`、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_generation_cache_drain_sync_create_append`、`test_generation_cache_incremental_matches_full_compute`、`test_get_computed_style_cache_invalidation`、`test_effective_rect_handler`（3 项）通过；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 12 秒探针 m134（els 1613、imgs 28）：gBCR 907 次共 370.9ms（诊断轮 m131 els 2360 为 1751.0ms/921 次）；原 42 次约 892.7ms 的目标降至 47 次 2.4ms，另一 56 次 310.5ms 目标降至 54 次 57.5ms。bilibili 3 次有效 fresh profile `loadMs` 为 6354 / 6040 / 6049 ms（中位数 6049ms，`els` 2325/1001/1637，较上一轮中位数 6737ms 下降约 0.69 秒）。

## 追加：视图重放跳过 handle 选择器全表重算与 gCS 队列按后缀惰性读取

- 临时诊断（写 `target/gcsdiag.log`/`target/applydiag.log`，已移除）显示 gCS handle 与 pending 视图重放调用 `apply_dom_mutations_full` 时，持久 `nodes` 表（bilibili 装载期 600–1900 handle）每批都被全量复制并逐 handle `unique_selector_for_node` 重算 `handle_selectors`（单批 `sels` 25–150ms，StyleFlushBarrier 空批也 26.8ms）；随后 `adopt_after_apply` 明无选择器可观察变化时也强制重建 fresh 表。另 `__zw_get_computed_style_by_handle` 每调用克隆整条 pending 队列（上千条）两次以上。
- `js_dom_bridge` 新增 `apply_dom_mutations_view`（内部 `apply_dom_mutations_impl(..., false)`）：视图槽/查询缓存重放忽略返回的 handle→selector 表时跳过全表 selector 计算；仅当 mutation 含结构变更、`id`/`class`/`name`/`target` 属性写或新增收养绑定时才标记 adopt dirty，`adopt_active` 时用 `UniqSelCtx::new(doc.instance_id/content_rev)` + `unique_selector_for_node_cached` 一次建 `DocUniqIndex` 复用；`adopt_after_apply` 回落 selector 也改用 cached 变体。`computed_style_cache`/`computed_style` 的视图重放调用切到 `apply_dom_mutations_view`。
- `computed_style_by_handle` 的 `pending` 改为 `pending_from(usize)` 后缀闭包；`ensure_handle_view_slot_from` 同键命中或链式增量只锁队列取 `[from..]`，调用方回调与 echo 臂不再复制整队列。
- 验证通过：`test_s421_pending_handle_rect_*`（2 项）、`test_s423_pending_selector_rect_*`（2 项）、`test_k147_fn_wire_pending_overlay_pins`、`test_g1b_handle_used_echo`、`test_get_computed_style_cache_invalidation`、`test_get_computed_style_dynamic_inline_r3030`、`test_generation_cache_drain_sync`（3 项）、`test_generation_cache_incremental`（2 项）、`p113_persisted_sys_*`（3 项）、`k75_`（2 项）、`editing_adopt`、`adopt_direct_binding`、`test_s10_adopt`、`test_effective_rect_handler`（3 项）、`unique_selector`（2 项）、`s1d`（4 项）、`k233`（3 项）；`cargo fmt --all -- --check`、`git diff --check` 通过。
- 诊断对比：apply `sels` 25–150ms → 0.0–5.8ms，整批 `apply` 26.8–48ms → 2–5ms（StyleFlushBarrier 空批 <3ms）；链式增量 `ensure` 中 `comp`（样式重算）仍占 5–112ms、冷/失败全量重建 90–105ms，为下一主目标。
- 当前 bilibili 3 次有效 fresh profile `loadMs` 为 6178 / 6141 / 6088 ms（中位数 6141ms，`els` 1627/1021/2312；与上一轮 6049ms 处噪声带，宿主调用成本下降但 load 仍受 V8/脚本与样式重算主导）。

## 追加：shim parentNode 缓存、R155 反查索引与 proxy 元数据 WeakMap

- 临时采样（shim get trap 计数/分属性计时/栈采样，已移除）：10 秒窗 proxy get 约 1000–1400 万次，其中 body 仅约 18 万次；body 采样耗时 parentNode 约 47ms（按 1/16 采样估算约 750ms），nextSibling/previousSibling/childNodes/firstChild 次之；`__zwHandle` 约 480 万次读取中过半来自 `_parentNodeFor` R155 全量 sweep（每树代际扫 `_handleChildren` 并逐 child 读代理 `.__zwHandle`，985–1273 次重建/10 秒，含大量 `createElementNS` SVG 图标句柄）。
- `_parentNodeFor` selector 臂复用 `_zwParentLinkCache`/`_zwParentLinkGen` 缓存宿主 `__zw_parent` 结果，并新增 `_zwParentProxyCache` 缓存包装 proxy；`parentNode` 在 get trap 顶层经 `_parentNodeResolve` 直入，绕开 memo/body 全链（pending parent/shadow 语义保持）。`createElementNS` 补盖 `_zwHandleCreateTag` 印章；R155 sweep 改为每树代际至多构建一次 childHandle→parentHandle 索引（原逐 handle 全扫）。
- 新增 `_zwProxyHandleOf` / `_zwProxySelOf` WeakMap 在 `_makeProxy` 与 `_zwIdlOwnMask` 建代理时登记 handle/sel，提供 `_zwProxyHandleFast` / `_zwProxySelFast`；`_zwPendingDeepFind`、`_zwNonElNodeEntry`、`_zwMakeCollection`、`_zwCollNodeKey`、`_zwHCLiveInvalidate`、`_zwFilterByTagNameNS` 内部读改走 WeakMap，避免热循环逐元素触发 get trap。
- 诊断对比：R155 full sweep 2292→7 次/8–10 秒，get trap 总次数约 1419 万→1200 万上下，`_parentNodeFor` 的 parentNode 采样耗时约 47→25ms（随后 top-level fast path 后退出 body 采样）；`node target\assemble_shim.cjs` + `node --check target\shim_check.js` 通过。
- 定向测试通过：`parent_node`（10）、`get_elements_by_tag_name`（7）、`create_element_ns`（3）、`document_parent_node`（1）、`live_childnodes`（1）、`effective_rect_handler`（3）、`generation_cache`（13）、`s421_pending_handle_rect`（2）、`s423_pending_selector_rect`（2）、`k147_fn_wire_pending_overlay_pins`、`g1b_handle_used_echo`、`get_computed_style_cache_invalidation`、`get_computed_style_dynamic_inline_r3030`、`p113_persisted_sys`（3）、`htmlcollection`（4）均通过；`clone` 3 项与 `is_connected_handle_orphan_identity_recheck_r5247` 在未改 shim 的 HEAD 上复现相同失败（基线问题）。
- 当前 bilibili 3 次有效 fresh profile `loadMs` 为 5885 / 5990 / 6068 ms（中位数 5990ms，`els` 1380/2260/1675；较上一轮中位数 6141ms 下降约 0.15 秒）。

## 追加：live NodeList refresh 代际快路

- V8 `--prof` 意式采样顶列 `_r140Refresh`：每次 `childNodes`/live NodeList 读取都 `_childNodeList` 重建融合视图并 O(N) 同步承载数组；无变更代际时重复读同列表仍反复遍历。`_r140Refresh` 增加 `(XPathDocRev, applyGeneration, ParentLinkGen, pendingAdded.length, pendingRemoved.length)` 五元快照短路，`_zwLiveNLSync` 钩子调用时强制清快照重算，保持 childList/本地文本/apply 换代后的 live 语义。
- 定向测试通过：`live_childnodes`、`htmlcollection`（4）、`child_nodes`（6）、`parent_node`（10）、`get_elements_by_tag_name`（7）、`first_child`、`next_sibling`；`node target\assemble_shim.cjs` + `node --check target\shim_check.js` 通过。`collection` 过滤中 `test_t8g_npo_iframe_scan_no_collection_leak` 失败与本次改动无交集（基线既有）。
- bilibili 两次 3 轮有效 fresh profile（重页面变体，els 2264–2325、imgs 38–41、req 202–207）：前一轮 6423/6014/6431（中位 6423），后一轮 5967/6106/6374（中位 6106ms）；同轮页面体量显著大于上一节 5990ms 轮（els 1380–1675），跨轮不可直接横比。

## 追加：增量级联多 changed 共享祖先链缓存

- 临时诊断（写 `target/stylediag.log`，已移除）显示增量样式调用中多 changed 批次（30 项/24 项/9 项）花费 31–40ms，其中祖先链样式重算占主体且重复；单 changed 大子树批次仍 62–78ms。`compute_styles_incremental_impl` 在单次调用内对非嵌套 changed 集缓存祖先链 `(ComputedStyle, CustomProperties, ContainerEntry)`，命中时复用并恢复 `custom_properties`/`container_chain` 状态；changed 存在祖先-后代嵌套时禁用缓存保持原语义。
- 新增 `test_incremental_multi_changed_chain_cache_matches_full` 验证两个 changed 节点共享祖先链时增量结果与全量 `compute_styles` 逐节点一致；`zero-style-system` incremental 过滤 15 项、`zero-engine` generation_cache 13 项通过；`cargo fmt --all`、`git diff --check` 通过。
- 诊断显示多 changed 批次缓存命中 332/276/97 次（30/24/9 项批次），comp 仍约 29–40ms；单 changed 大容器子树重算约 78ms，为后续样式匹配主体目标。

## 追加：文档 base URL 代际缓存

- 临时 get trap 采样（已移除）显示 `nodeType`/`tagName`/`__zwHandle` 读主源为 `_zwDocBaseURL` 每次 URL 解析都 `document.querySelectorAll('base')` 全文档扫描（bilibili 无 base 时也反复扫描 pending 与宿主视图；脚本/资源 URL 解析期产生数百万次 `nodeType`/`tagName` 读）。
- `_zwDocBaseURL` 增加无 base 路径的 fallback 结果缓存，键为 `(location.href, XPathDocRev, ApplyGeneration, ParentLinkGen, pendingAdded.length, pendingRemoved.length, _zwPAGen)`；任一代际变化重新扫描；存在 `<base>` 时仍走实时查找与 CSP 门不缓存，保持动态 `<base href>` 语义。
- 动态验证：bilibili 页面注入 `<base href>` 后 `document.baseURI` 立即反映新 URL、改 href 同步更新；定向 `test_r5325_form_action_reflection_document_url_vs_base` 通过；`node target\assemble_shim.cjs` + `node --check target\shim_check.js` 通过。
- bilibili 3 次有效 fresh profile `loadMs` 为 6103 / 5677 / 6105 ms（中位数 6103ms，`els` 1691/1645/1645；最低单次 5677ms，页面变体与网络波动仍主导中位数）。

## 追加：跨 IIFE 代理元数据登记

- `_zwIdlOwnMask` 位于主 shim IIFE 外的 part06，无法直接访问闭包内 `_zwProxyHandleOf`/`_zwProxySelOf`（此前 try/catch 静默失败，`_k94proxy` 热读仍回落 proxy trap）。主 IIFE 暴露 `globalThis.__zwProxyMetaSetFrom(proxy, src)`，`_zwIdlOwnMask` 构造 `_k94proxy` 后调用登记 handle/sel；`_zwProxyHandleFast`/`_zwProxySelFast` 在非元素集合循环（tagNameNS/all collections/pending find）即 O(1) WeakMap 命中。
- 定向测试通过：`create_element_ns`（3）、`document_parent_node`、`get_elements_by_tag_name`（7）、`htmlcollection`（4）、`live_childnodes`、`parent_node`（10）、`effective_rect_handler`（3）、`generation_cache`（13）；`node --check target\shim_check.js` 通过。小型页面 3 次有效 fresh profile `loadMs` 6131 / 6203 / 6093 ms（中位数 6131ms，`els` 969/970/969）。

## 追加：base URL 缓存键去除普通 mutation 失效

- 探针复查显示首版 key `(href, XPathDocRev, ApplyGeneration, ParentLinkGen, pendingAdded/removed.length, _zwPAGen)` 在装载期每次普通 mutation 后失效，`__zw_query_all` 仍 85–160 次/12 秒。改为无 base 态仅键 `(href, ApplyGeneration)`：`_zwHCLiveInvalidate` 的 childList `addFlat` 展平扫描一旦发现 `BASE` 标签立即置空 `__zwDocBaseURLCache`；普通 attr/text/非 base 节点插入/删除不再使缓存失效（存在 base 时仍实时查找不缓存）。
- 验证：12 秒探针（els 962）`__zw_query_all` 160→11 次/12 秒，`__zw_contains` 44027→6951、总宿主回调 1798→1425ms（页面体量 1637→962 同步缩小）；动态注入 `<base href>`、改 href 的 `document.baseURI` 验证通过；`test_r5325_form_action_reflection_document_url_vs_base`、`parent_node`（10）、`effective_rect_handler`（3）、`get_elements_by_tag_name`（7）、`live_childnodes` 通过；shim 语法检查通过。
- 小型页面 3 次有效 fresh profile `loadMs` 6474 / 6219 / 6258 ms（中位数 6258ms，`els` 969/969/969）；缓存消除后 load 未显著变化，说明宿主 base 查询已非剩余主瓶颈。

## 追加：pending parsed 候选代际缓存与 HCLive 内部 fast helper

- 装载期 5.2 秒 get trap 栈采样（已移除）在 base 缓存后显示 `_zwPendingParsedForSel` 的 `_zwPendingByParent.forEach` 是剩余最大 `__zwHandle`/`nodeType` 读源（sibling 热读每次重扫全桶）。新增 `_zwPendingParsedCache` 按 `(XPathDocRev, _zwPAGen, pendingAdded/removed 长度, ApplyGeneration)` 缓存候选 parsed pending 节点与签名，空候选时后续 sibling 查询 O(1) 返回；`_zwPendingByParent.size === 0` 直接早退。
- `_zwHCLiveInvalidate` 移除表中 `_rv45`/`_rv`/`_rn`/`nd0` 的 `.__zwHandle`/`.__zwSelector` 读改走 `_zwProxyHandleFast`/`_zwProxySelFast`，避免 remove 批逐节点触发 get trap。
- 定向测试通过：`parent_node`（10）、`child_nodes`（6）、`next_sibling`、`htmlcollection`（4）、`get_elements_by_tag_name`（7）、`insert_adjacent`（22）、`adjacent`（25）、`populate`、`r4000`、`pending`（23）、`s421_pending_handle_rect`（2）、`s423_pending_selector_rect`（2）、`effective_rect_handler`（3）、`generation_cache`（13）；shim 语法检查通过。
- 小型页面 3 次有效 fresh profile `loadMs` 6195 / 6270 / 6133 ms（中位数 6195ms，`els` 969/969/969）。

## 追加：decodeImageBitmapMeta 的 WebP 容器头尺寸快路

- 探针（els 963，5.2 秒窗）显示 `__zw_canvas_op` 135 次 132.6ms 中 `decodeImageBitmapMeta` 占 79 次 120.2ms；采样源 URI 头部确认全部是 24 张 WebP data URI（`UklGR` 开头、base64 长度 6.8KB–115KB），每张首次完整解码 3–10ms、同源重复读命中尺寸缓存。
- `image_cache` 新增 `decode_data_uri_dimensions` / `decode_image_dimensions`：WebP 魔数走 `image_webp::WebPDecoder::new` 容器头路径（只建 chunk 索引与校验必要 chunk，`dimensions()` 取自 VP8/VP8L/VP8X 头），其余格式与头解析失败回落完整 `decode_image_bytes`，错误语义不变。`canvas.rs` 的 `decodeImageBitmapMeta` 改调该入口。
- 验证：新增 `decode_data_uri_dimensions_matches_full_decode`（green_4x3.webp 4×3、animated.webp 100×100、PNG 回落、损坏 WebP 仍 Err）与 canvas meta 缓存测试均通过；5.2 秒探针（els 1010）`__zw_canvas_op` 171 次 27.8ms，其中 `decodeImageBitmapMeta` 单源首解降至 0.3–2.5ms（原 3–10ms）。
- 小型页面 fresh profile `loadMs` 6253 / 6543 / 6974 ms（`els` 970/970/970、`req` 169/170/170，本轮页面变体请求数高于上轮）；探针侧宿主 canvas 回调净减少约 105ms/5.2 秒窗。

## 追加：currentScript 索引解析快路与无模板 DPU 快判

- 临时诊断（`__zwSCDiag`，已移除）显示 `__zw_set_current_script` 16 次 80.6ms 中 77.0ms 在 `resMs`：renderer/browser 页面脚本路径未 stamp `__zwParseScriptSelMap`，回落到 `document.getElementsByTagName('script')`（`_zwDocAllElements` 全文档枚举 + 逐元素 proxy 包装 + tag 过滤 ~4.8ms/次）。同时 `__zwDpuApplyBefore` 每脚本边界调用 `_dpuEnsureCollected` 的 `getElementsByTagName('template')` 也走同一全量枚举（~2.9ms/次）。
- 优化：`__zw_set_current_script` 无序表分支改调 host `__zw_query_all('script')` 取 script 选中项再用 `_wrapSelector` 包装（保持 gETB 同款 sel proxy；`_zwQueryWrapIdentity` 会触发 k233 收养/身份切换，实测把 `_zwIsRemovedNode` 等后续成本放大，未采用），回调缺席/越界回落 gETB；`_dpuEnsureCollected` 在 pending 增删为空时先以 `__zw_query_all('template')` 判无模板直接返回空队列；currentScript getter 优先返回 `_zwCurrentScriptEl` 快照，`__zw_clear_current_script` 同步清快照；新增 `__zw_set_current_script_by_src(url)`（`document.scripts` 逆序匹配 + gETB 回落）供 `runtime.rs` 动态脚本 setup 使用（原 JS setup 也逐脚本枚举 gETB）。
- 定向测试通过：`parent_node`（10）、`test_classic_strict_lane_uncaught_report_and_load_s335`、`test_window_onerror_legacy_five_arg_adapter_and_report_position_s336`、`test_s10k29_eval_gate_classic_wrapper_checkpoint_pin`；`template` 过滤 23 过 1 失败为既有基线 `test_template_clone_checkbox_activation_r155`；`inert_script_transfer_faces_k382` 在 clean HEAD 复现同样失败（基线，非本轮）。shim 语法检查通过。
- 5.2 秒探针（els 963）`__zw_set_current_script` 80.6→50.5ms（max 3.9ms，16 次），宿主总回调 ~1192.9ms；小型页面 fresh profile 3 次 `loadMs` 6105 / 6037 / 6104 ms（`els` 969/969/970、`req` 150/149/170，中位数 6104ms）。

## 追加：样式级联伪元素 before/after 无关声明快筛

- 临时诊断（`hv_slot`/`st_full`/`st_inc` 写 `target/stylediag.log`，已移除）显示 handle 视图槽满级联 `full ~70-98ms` 中 `compute_styles_for_doc_full` 的 `collect` 仅 2ms、样式递归 `rec ~65-90ms`；K3 探针（`ZW_K3_STYLE_PROBE`）细分 963 元素全量级联 `wall ~70ms`：`match 23ms`、`cascade 3.5ms`、`computed 44ms`，`pseudo=1927`（每元素 `::before`/`::after` 各一次）而 `elements=963`；`style_cache_hit=0`（CSS 含属性/伪类选择器禁用 StyleKey 缓存）。
- 伪元素候选诊断（已移除）确认 bilibili 全站 reset 规则对每个元素都命中 `::before`/`::after` 3 条声明：`-webkit-box-sizing: inherit; box-sizing: inherit; -webkit-tap-highlight-color: transparent`——不改 content/color/background 存储门，但仍使每元素构造两次完整伪级联（媒体/容器上下文 + 候选收集 + 大对象克隆）。
- `attach_pseudo_elements` 新增快筛：非 `<q>` 且无 shadow 宿主/slotted/part 额外来源时，先以同源媒体/容器上下文预收 before/after 声明；双端均不含 `content`/`color`/`background`/`background-color`/`all`/自定义属性（`--*`）则等价默认早返（content Normal、color 继承 elem_style、bg Transparent）零存储门，跳过两次 `compute_element_style_internal` 伪级联；有相关声明/特殊来源仍走原完整路径。`before`/`after` 存储门改为 `Option` 守卫。
- 验证：K3 探针（963 元素）`pseudo` 1927→38、全量级联 `wall ~70→45ms`（`match 23→17ms`、`computed 44→26ms`）；5.2 秒探针（els 963）宿主总回调 1192.9→1013.6ms，`__zw_get_computed_style_by_handle` 340-455→262.7ms（15 次，max 95.9ms），`__zw_getBoundingClientRect` ~245→214.2ms；样式/引擎 `pseudo` 过滤 75+32 项通过，shim 未改动。
- 小型页面 fresh profile 3 次 `loadMs` 6071 / 6060 / 5989 ms（`els` 926/926/927、`req` 150/151/170）；相邻页变体元素数略少，探针侧级联收益更稳定。

## 追加：伪元素整块跳过（无特殊伪源页面）

- 在 before/after 无关声明判定基础上继续：若页仅含通用 before/after reset 类规则，且无 `::marker`（li）、`::placeholder` 宿主（input/textarea）、`::selection`/`::first-letter`/`::first-line`/`::scroll-button`/异种伪元素规则、无 shadow host/slotted/part 来源、元素无 `scroll-marker-group` 且父无 `scroll-marker-group`，预收双声明均不触存储门时，直接跳过整段伪元素挂载（免 `computed.clone()` 3.3KB、`saved_custom.clone()` 与容器条目/恢复路径）。`pseudo_decls_affect_gate` 抽为共享 helper。
- 验证：`zero-style-system --lib pseudo` 75 项通过；5.2 秒探针（els 928）宿主总回调 961.1ms，`__zw_get_computed_style_by_handle` 15 次 255.8ms（max 93.6ms），`__zw_getBoundingClientRect` 383 次 211.7ms（max 81.6ms）；页面变体差异下与上一提交同量级，确认无回退。

## 追加：无容器查询消费者页跳过容器链与属性快照

- 级联递归原对每个元素构造 `ContainerEntry`（含 `element_attrs_snapshot` 全属性 HashMap）并压入 `container_chain`，供 `@container` 与 `cq*` 单位消费。bilibili 三张样式表（2451 条规则）经扫描不含 `@container`/`cq*` 单位/`@function`，内联 `style` 也无 `cq*` 单位，容器上下文在该页不可观察。
- `StyleSystem` 新增 `container_context_active`：全量入口按文档/影子样式表与内联 `style` 扫描判定，增量入口同样判定；`false` 时跳过每元素容器条目创建、属性快照、伪元素临时入链与 `container_context_from_chain`，增量 `chain_cache` 的容器位改 `Option`。命中 `@container`、`@function` 容器条件或任一 `cq*` 单位（含 keyframes/@position-try/@property initial-value 与内联 `style`、shadow 子树）仍走完整容器链。
- 验证：`zero-style-system --lib container` 152 项、`pseudo` 75 项通过；`cargo fmt --all`、`git diff --check` 通过。K3 探针 `wall 42–44ms`（同页 45–47ms），5.2 秒探针（els 927）宿主总回调 921.6ms，`__zw_get_computed_style_by_handle` 175.9ms、`__zw_getBoundingClientRect` 195.5ms、`__zw_set_current_script` 49.5ms。小型页 fresh profile 3 次 `loadMs` 6310 / 6499 / 6697 ms（`els` 2260/973/926、`req` 232/152/151，页面变体与网络波动主导）。

## 追加：增量 changed 过滤被祖先覆盖的后代

- 临时诊断（`ZW_HV_DIAG` 写 `target/hvdiag.log`，已移除）显示 handle 视图槽链式增量在追加 393 个新样式节点时 `style dt=82.2ms`：`changed` 含祖先-后代嵌套时原逻辑保守禁用 `chain_cache`，且对每个 changed 节点各自调用 `compute_styles_recursive` 重算整棵子树，批量新增嵌套子树退化为重复子树递归。
- `compute_styles_incremental_impl` 先构造 `process_changed`：去重并过滤祖先也在 `changed` 中的后代（祖先子树递归已按最终 DOM 重算全部后代）；剩余顶层节点互无祖先关系，统一启用 `chain_cache`。新增 `test_incremental_nested_changed_subtree_matches_full` 覆盖嵌套 changed + 新增子树与全量级联逐值一致。
- 验证：`zero-style-system --lib incremental` 16 项、新增测试通过；小型页 fresh profile 3 次 `loadMs` 6177 / 6147 / 6183 ms（中位数 6177ms，`els` 973/926/926、`req` 171/150/151），较上一轮中位数 6499ms 降低约 322ms。

## 追加：样式表收集去重复 AST 克隆

- `compute_styles_for_doc_full` 每次全量重建调用 `memoized_external_sheet` 取解析表后，`collect_stylesheets_with_parsed_external` 经 `pre_parsed: Option<&Stylesheet>` 在 `parse_sheets_with_doc_mixins` 再 `sheet.clone()` 一次（2451 规则 AST 双份深拷贝）；外链结构化条目在场时 collector 走条目交错装配并忽略 blob 预解析表，该克隆完全无用。
- 改 `collect_stylesheets_with_parsed_external` / `parse_sheets_with_doc_mixins` 接收 `Option<Stylesheet>` 所有权，预解析表直接 move 入输出；`memoized_external_sheet` 在 `active_external_css_entries()` 非空时直接返 `None`，跳过无用 AST 克隆。`zero-engine --lib mixin` 10 项通过；5.2 秒探针（els 928）宿主总回调 906.8ms（gCS 173.5ms、gBCR 188.8ms，较上一同量级探针 921.6ms / 175.9ms / 195.5ms）。

## 追加：子树 querySelectorAll 视图代际备忘

- 探针细分（`__zw_query_all_sub` detail）显示 304 次调用 42.7ms 中 252 次（后一轮 308 次 50.3ms）是同一 `head >> meta` 子树查询（`head.getElementsByTagName('meta')` 路径反复扫描 head 子树）。
- 新增 `SUB_QUERY_ALL_MEMO`：键 = `(dom_arc, mut_arc, count, drain_gen, view_gen, applied)` + `elem_sel`/`sel` 二层表（与 `TAG_MEMO` 同视图恒等式 + 已应用游标）；同视图代际重复子树查询直接返回记忆串，键变即整表作废，不跨 pending 污染。
- 验证：`zero-engine --lib query_all` 3 项通过；5.2 秒探针（els 927）`__zw_query_all_sub` 312 次 21.3ms（对照前次 304 次 42.7ms，减少约 21ms；该轮 gBCR 波动放大，宿主总回调不作同量级横比）。

## 追加：`_realTag` 显式 type selector 文本自证

- 探针 detail（els 928，8,320 次 / 44.4ms）显示 `__zw_get_tag` 仍为热回调：大量 selectors 为 `html`、`div.container`、`main.bili-feed4-layout`、`body.win` 等显式 type selector，而 `_realTag` 在 tag/epoch 章未命中时仍打宿主 `__zw_get_tag`。
- `part03.js` 的 `_realTag` 增加首段 type selector 自证快路（ASCII ident token 后接 `.`/`[`/`:`/组合器/空白或串尾；`#id` 边界、`ns|tag`、`.class`/`[attr]`/`*`/伪类/转义开头不命中）：tag 由 CSS Selectors 4 §3.1 type selector 语义自证，直接 ASCII 大写返回；其余 sel/handle 仍走原 `_zwTagCache`/`_zwP39TagSeen`/`__zw_get_tag` 权威链。
- 验证：5.2 秒探针（els 1224）`__zw_get_tag` 384 次 0.9ms（对照前一轮 els 928 的 8,349 次 42.9ms；探针宿主日总回调 730ms，页面变体不同不作跨轮横比）。`zero-engine --lib tag` 59 项通过；剩余 3 项失败（P39 `realtag_stamp_mismatch...`、`tag_authority_evolution...`、`pipeline_inline::test_inline_style_tag_hidden_in_layout`）在 clean HEAD 同样复现（`p39` 过滤基线 4 项失败），非本轮引入。

## 追加：`__zw_parse_url` 纯函数结果备忘

- 探针 detail（els 1221）显示 `__zw_parse_url` 5,774 次 17.0ms，其中 4,192 次重复解析 `https://www.bilibili.com/`（空 base，9.5ms）+ 473 次同 URL（带自身 base，1.1ms）；`parse_url_to_json` 为纯函数，重复解析占大头。
- `js_dom_bridge.rs` 新增线程局部 `PARSE_URL_MEMO`（`(input, base)` → 组件 JSON，容量 256，总长 >4096 不入表）；命中直接克隆结果，未命中计算后回填，解析失败/IDNA 回落语义不变。`zero-engine --lib r2780` 2 项 URL setter/解析测试通过。
- 验证：5.2 秒探针（els 1209）`__zw_parse_url` 4,925 次 6.5ms（对照前 5,774 次 17.0ms，减少约 10.5ms）；该轮宿主总回调 615ms（页面变体/耗时不作跨轮横比）。

## 追加：单次布局 compute 内文本测量备忘

- 布局探针（`ZEROWEB_LAYOUT_PROBE`，`layoutprobe` 行）显示单帧 layout ~92ms 中 taffy 首趟 `measure1_ms ~45ms`（1,250 次文本/IFC 测量）、merge 轮 `measure_merge_ms ~11.7ms`（354 次）；同一次 `compute_with_img_intrinsic` 内重复约束的文本节点测量被多次重算。
- `inline_finalization.rs` 新增线程局部 `MEASURE_MEMO`：`MeasureMemoKey` 编码 `(doc/styles/img 指针, dom_id, known_dimensions, available_space, run_in_prepended, taffy_ar, 字体上下文指针)` → `(Size, MeasureBaselines)`；`MeasureMemoGuard` RAII 仅在 `compute_with_img_intrinsic` 作用域内启用、退出清表（直接 `measure_text_content` 单测/外部调用不走缓存，无跨 compute stale）。`engine.rs` 在 compute 入口挂 guard。
- 验证：`zero-layout-engine --lib measure` 33 项通过；`layoutprobe` 显示 big frame `measure_merge_ms 11.7→0.55ms`、`compute_merge_ms 12.5→1.2ms`，小帧 `measure_merge 0.69→0.04ms`。bilibili 3 次有效 fresh profile `loadMs` 6117 / 6188 / 7205 ms（前轮 6220 / 6421 / 6341 ms，中位 6188 vs 6341；els 1234/1224/1233）。

## 追加：apply 后立即向 worker 同步新 DOM 快照

- 临时诊断（`ZW_HV_TRACE` 写 `target/hv-trace4.log`，已移除）显示 handle 视图槽全量重建（约 66–109ms/次，12 秒窗多次）与 worker `dom_html` 快照滞后有关：`apply_recorded_mutations` 应用后先更新 `ctx.html` 并发布 drain 记录，但 worker 侧 `dom_html` 要等下一脚本 `execute_chunk` 才更新；中间的宿主回调仍读旧 html，`sync_handle_view_drain` 因尾批 `new_html` 与旧 `html` 不符而退化为全量 parse+级联。
- `apps/renderer/src/page_scripts.rs` 的 `apply_recorded_mutations` 在两条成功分支（webview 直接 apply、HTML 回写）更新 `ctx.html` 后立即调用 `ctx.js_worker.set_dom_snapshot_priority(&new_html, ctx.url)`；该命令走优先通道，先于 `notify_shim_apply_generation`/后续脚本消费，下一 `execute_chunk` 的相同快照由去重快道跳过，不增加快照次数。
- 验证：`zero-renderer --lib page_scripts` 56 通过、5 失败（`finish_page_load_batches_and_dedupes_link_events_p102`、`finish_page_load_chunks_link_events_in_order_p104`、`finish_page_load_dispatches_link_event_r2944`、`link_chunks_normal_queue_lets_prio_precede_p105`、`prevented_beforeinput_does_not_mutate_value` 在 clean HEAD 复现相同 5 失败，为既有基线）；12 秒探针（els 1177）`__zw_get_computed_style_by_handle` 214.1→204.9ms（7 次，max 114.8→108.9ms）、`__zw_getBoundingClientRect` 102.7→100.8ms（493/496 次），宿主总回调 965.3→973.8ms（query_all_sub 等页面变体波动）。bilibili 3 次有效 fresh profile `loadMs` 6198 / 6434 / 6943 ms（中位数 6434ms，els 1220/1177/1223；前轮中位 6188ms，噪声带内，暂未证明显著 load 收益）。

## 追加：计算样式解析消费级联基样式所有权

- K3 样式探针（`ZW_K3_STYLE_PROBE`）显示 bilibili 全量样式 1,286 元素约 60ms：match 23ms、cascade 2.8ms、computed 35ms；全量样式在装载期多个 frame/handle 视图重建中重复执行。`resolve_computed_style_with_container` 原先接收 `&ComputedStyle` 后每元素 `style.clone()` 一份约 3.3KB 的基样式再就地解析（含 Vec/String/Arc 字段克隆）。
- `computed.rs` 新增 `resolve_computed_style_with_container_owned`，直接消费 `ComputedStyle` 所有权并在 `resolve_font_size`/font-relative 前置读取后原地写回；公开 `resolve_computed_style_with_container` 保留为对旧签名的克隆包装以兼容既有调用/测试；`lib.rs` 的级联后计算路径改调 owned 入口（调用后不再使用基样式）。
- 验证：`zero-style-system --lib pseudo` 75 项、`container` 152 项通过；`cargo fmt --all -- --check` 通过。K3 探针（elements≥1200）同页前后对比：平均 full style wall 61.1→59.3ms、computed 35.2→33.0ms（match 22.9→23.5ms 为同量级波动）；每次全量样式约省 2ms。

## 追加：无 env/var/ident 的级联值跳过 var 解析

- K3 探针 `computed_ms` 仍约 33ms：`resolve_var_in_cascaded` 对每个非 `--` 级联值都执行 `resolve_env`、`resolve_var_checked`、`ident` 扫描与再次 `resolve_env`，即使普通值（`block`/`none`/`0` 等，无 env()/var()/ident()）也逐值克隆两次。bilibili 全量 1,286 元素重复运行。
- `lib.rs` 的 `resolve_var_in_cascaded` 在非自定义属性分支前加纯函数快路：`!contains_env_function(v) && !contains_var_function(v) && !ident::has_ident_call(v)` 时直接 `Some((k.clone(), v.clone()))`；语义等价（完整路径对无函数调用值最终原样返回）。
- 验证：`zero-style-system --lib pseudo` 75、`container` 152 项通过；K3 探针（elements≥1200，同页前后）平均 wall 59.3→56.9ms、computed 33.0→31.4ms（match 23.5→22.7ms 同量级波动），每次全量样式约再省 2.4ms；`cargo fmt --all -- --check` 通过。

## 追加：`has_ident_call` 去掉逐值小写分配

- K3 探针指出 computed 仍约 31ms，其中 `resolve_var_in_cascaded` 快路对每个普通声明值都会调用 `has_ident_call`，而旧实现先 `value.to_ascii_lowercase()` 分配一份新串再扫 `ident(`；bilibili 全量 1,286 元素 × 多声明属性反复分配。
- `property/ident.rs` 的 `has_ident_call` 改为直接逐字节 `eq_ignore_ascii_case(b"ident(")` 匹配（保持 string token 跳越与词边界语义），不再分配小写副本。功能等价测试 `zero-style-system --lib ident` 20 项通过。
- K3 探针（elements≥1200，同页前后）平均 wall 56.85→56.03ms、computed 31.44→30.98ms（match 22.72→22.34ms 同量级波动）；`cargo fmt --all -- --check` 通过。

## 追加：主渲染管线复用外部 CSS 已解析 AST

- 探针 census 显示主渲染大帧 `style_ms` 约 75–85ms；其中外部 CSS（bilibili 聚合样式文本）在各帧被重复 tokenize + parse，而 `js_dom_bridge` 的 gCS 兜底路径已有按精确 css 文本记忆化的 `memoized_external_sheet`。
- `collect_stylesheets` 改走 `memoized_external_sheet(css)` 后传入 `collect_stylesheets_with_parsed_external`，与 gCS 路径共用同一 memo；`@mixin` 聚合非空且首表含 `@apply` 时仍由 `parse_sheets_with_doc_mixins` 的既有适用门丢弃预解析结果并重 parse，条目交错分支（entries 非空）保持原行为。
- 验证：`zero-engine --lib mixin` 10 项通过；`cargo fmt --all -- --check` 通过；`ZW_JS_WORKER_CENSUS` 同页大帧 `style_ms` 约从 77–84ms 降到 72–83ms（约 3–4ms/帧）；fresh profile bilibili 3 次 `loadMs` 6151 / 6057 / 7122 ms（中位 6151ms，前轮 6434ms，波动带内偏正向）。

## 追加：行内布局复用容器 font 度量与预解析字体列表

- 临时探针（`ZW_IL_DIAG`/`ZW_MI_DIAG`，已还原）显示 bilibili 大帧 `measure1_ms ~41ms` 主要耗在约 1,100 个行内 span 的 IFC layout：每元素 setup ~16us（逐次 `font_id_for_style` 逐族解析、`resolve_font_metrics_with_provider`）、collect ~27us（每个文本 run 再次解析同 style 度量、重复 `ordered_font_ids_for_style` 逐族字体解析并分配 Vec、TextTransform None 仍分配克隆串）。
- `inline/mod.rs` 的 `layout()` 不再无条件求 `container_font_id`（仅 line-clamp 生效臂求值）；新增 `container_metrics_captured` 标记，直接 `collect_inline_items` 单元调用不复用默认容器度量。
- `inline/collect_items.rs`：直接文本子无自身样式时复用容器已解析的 `font_size`/strut `line_height`/`Ahem` 判定；`run_ws` 复用已取 `parent_id`；`TextTransformValue::None | MathAuto` 直接转移文本所有权免克隆；新增 `vertical_metric_font_ids`，优先用布局 pass 预解析的 `font_ids_overrides`（含多 face 有序列表），缺省才回退逐族解析。
- 验证：`zero-layout-engine --lib r5404_first_line_lh` 3 项、`r5453` 3 项、`glyph` 3 项、`fallback` 39 项、`content_height` 10 项通过；`cargo fmt --all -- --check` 通过。clean HEAD 复现 `r5514_plain_span_block_pct_unchanged` 失败为既有基线。`ZEROWEB_LAYOUT_PROBE` 大帧（els 1275–1276）平均 `measure1_ms 41.18→10.36ms`、`compute1_ms 43.18→12.29ms`；fresh profile bilibili 3 次 `loadMs` 6006 / 6052 / 5887 ms（中位 6006ms，前轮 6151ms）。

## 追加：布局热路径 env 开关线程局部快照

- 临时 PDIAG/LPDIAG（`ZW_PIPE_DIAG`，已还原）显示布局大帧 44–48ms 中 `apply_intrinsic_content_sizing` 约 10ms、`remeasure_text_with_float_exclusions` 约 5ms，`intrinsic_sizing.rs`/`engine/sizing.rs`/`inline_finalization.rs` 在递归/逐节点路径反复调用 `std::env::var`（Windows 每次取全局环境锁并分配字符串）。
- 新增 `layout-engine/src/env_cache.rs`：线程局部 `HashMap` 缓存 `ZW_*` 开关首次读取（`default_on` / `is_one`），把 `intrinsic_sizing.rs` 34 处、`engine/sizing.rs` 22 处、`inline_finalization.rs` 32 处热路径 env 读取替换为查表；保留原有 LazyLock/OnceLock 静态项与动态测试入口不动。
- 验证：`zero-layout-engine --lib intrinsic` 232 项、`float_remeasure` 2 项通过；`cargo fmt --all -- --check` 通过；`ZEROWEB_LAYOUT_PROBE` 大帧（els≥1200）平均 `measure1_ms 10.36→10.08ms`、`compute1_ms 12.29→12.14ms`；fresh profile bilibili 3 次 `loadMs` 6187 / 6184 / 6211 ms（中位 6187ms，前轮 6006ms，属页面/网络波动带；环境读取已从热点缩减）。

## 追加：intrinsic 宽度单次 sizing pass 备忘

- 临时 `SIZDIAG`（写 `ZW_PIPE_DIAG`，已还原）显示 `apply_intrinsic_content_sizing` 的 8.6ms 集中在 5 个 flex/grid 容器（其中 4 个 `width:min/max-content`），嵌套测量反复重算同一子树/子盒的 `box_content_max_width_inner`、`block_intrinsic_width_ex` 与 flex/grid intrinsic 宽度。
- `intrinsic_sizing.rs` 新增线程局部 `INTRINSIC_WIDTH_MEMO` 与 `IntrinsicWidthMemoGuard`：`apply_intrinsic_content_sizing` 入口建立单次 pass 作用域（退出恢复外层，嵌套调用安全），按 `(&LayoutBox 指针, 函数/模式 tag)` 备忘五项 intrinsic 宽度结果；无 guard（单测、其他调用点）不启用缓存，避免跨 pass 陈旧。
- 验证：`zero-layout-engine --lib intrinsic` 232 项、`sizing` 173 项通过；`cargo fmt --all -- --check` 通过；`SIZDIAG` 单帧 intrinsic 测量 `~8.6ms→2.4ms`；fresh profile bilibili 3 次 `loadMs` 6304 / 5960 / 6011 ms（中位 6011ms，前轮 6187ms）。

## 追加：伪元素存储门早筛按门属性分桶

- 临时 `SDIAG`（`ZW_PIPE_DIAG`，已还原）显示 style DFS 约 68–72ms，其中 `attach_pseudo_elements` 约 8.3ms：bilibili 含 `::before`/`::after` 规则时，每元素仍用全量伪声明收集预筛双端（含层级 map/结果 Vec/全伪规则桶），即使规则只含 reset 属性。
- `matcher/mod.rs` 的 `RuleListIndex` 新增 `pseudo_gate_by_tail` 镜像桶，仅收录声明含 `content`/`color`/`background`/`background-color`/`all`/`--*` 的伪元素规则；新增 `collect_pseudo_gate_declarations_with_media`，先以 `gate_pseudo_candidate_present` 递归各嵌套规则表/`element_candidates` 确认该元素有任何门属性伪规则候选，否则直接返回空（不分配 layer_map/Vec、不走 collect 走查），命中时线程局部切换 gate 桶走既有完整媒体/容器/层级收集。
- `attach_pseudo_elements` 两处 before/after 预筛改用 gate 收集。验证：`zero-style-system --lib pseudo` 75 项通过；`matcher` 512 项通过，2 项 `test_property_supported_*` 为既有基线失败；`cargo fmt --all -- --check` 通过；`SDIAG` 单帧 `attach` 约 `8.3ms→4.25ms`；fresh profile bilibili 3 次 `loadMs` 6760 / 5956 / 5940 ms（中位 5956ms，前轮 6011ms）。

## 追加：门伪元素候选早筛加精确选择器匹配

- `gate_pseudo_candidate_present` 原先仅以 `element_candidates` 非空即触发完整收集；右端桶对提示/通用候选存在大量假阳，继续为未命中元素分配并走收集器。改为按候选 `(ri, si)` 取实际选择器并调用 `matches_selector_for_pseudo` 精确确认主体匹配（媒体条件仍保守不评估，命中后交完整收集器裁定）；嵌套规则表经 `nested_block_inner_rules` 取对应内层规则递归。
- 验证：`zero-style-system --lib pseudo` 75 项通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次 `loadMs` 6151 / 6678 / 6252 ms（中位 6252ms，页面/网络波动带内）。

## 追加：样式热路径 env 开关线程局部快照

- 样式计算每元素在 `computed.rs` 的 `resolve_computed_style_with_container_owned` 读取 3 个根/相对单位开关，另 `ua_default_display`、级联/简写/属性解析热路径反复读取 `ZW_SELECT_SUPPRESS_OPTIONS`、`ZW_ALL_SHORTHAND`、`ZW_REVERT_LAYER`、`ZW_SHORTHAND_VAR` 等开关；Windows `std::env::var` 每次取全局环境锁并分配字符串。
- 新增 `style-system/src/env_cache.rs`（线程局部 `HashMap` 缓存 `default_on`/`is_one`），替换 `computed.rs`、`lib.rs`、`cascade.rs`、`apply_advanced.rs`、`shorthand/mod.rs`、`font_feature_values.rs` 共 26 处热路径 env 读取。
- 验证：`zero-style-system --lib pseudo` 75 项、`shorthand` 470 项通过；`cargo fmt --all -- --check` 通过；同页探针大帧 `style_ms` 约 `78.8→70.9–72.2ms`、`layout_ms` 约 `38.3→32.5–33.2ms`（页面/网络相位差异同在带内）；fresh profile bilibili 3 次 `loadMs` 6095 / 6000 / 5908 ms（中位 6000ms，前轮 6252ms）。

## 追加：样式值扫描去逐值分配

- `compute_element_style_internal` 每元素对 `resolved_cascaded` 全值运行 `contains_inherit_call` 与 `has_dashed_function_call`：旧实现分别每值 `to_ascii_lowercase().contains(...)` 分配整串、每值收集 `Vec<(usize, char)>` 后二次遍历；bilibili 1160 元素 × 多声明每帧产生十余万临时串/Vec。
- `contains_inherit_call` 改为无分配 ASCII 大小写不敏感字节窗口扫描；`has_dashed_function_call` 改为 `--` 快筛 + `char_indices` 单趟状态扫描（保持 ident 边界、至少一字符名、`(` 尾判语义）。定向验证：`zero-style-system --lib custom_function` 49 项、`inherit` 241 项通过；`cargo fmt --all -- --check` 通过。
- 探针（1160 元素及相邻变体）`style_ms` 仍受页面变体主导；fresh profile bilibili 3 次 `loadMs` 5955 / 6990 / 5873 ms（中位 5955ms，前轮 6000ms，最低 5873ms）。

## 追加：var 解析结果表预分配与无 @property 页注册站门禁

- 临时 `COMPDIAG`（`ZW_COMP_DIAG`，已还原）显示计算样式 29ms 拆分：`inherit` 12ms、`custom` 5.5ms、`xform` 4.9ms、`varres` 3.4ms、`compute` 1.2ms。
- `resolve_var_in_cascaded` 的 `filter_map().collect()` 因 `size_hint().0 = 0` 从零容量反复扩容；改为 `HashMap::with_capacity(cascaded.len())` 后 `extend`。`compute_element_style_internal` 中 `own_typed_registered_active`、`has_var_values` 先判断 `registered_properties` 非空再扫描 cascaded/custom map，空白注册页免逐元素全表扫描。
- 验证：`zero-style-system --lib inherit` 241 项、`var` 191 项通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次 `loadMs` 6103 / 6316 / 6041 ms（中位 6103ms，页面/网络波动带内）。

## 追加：if()/substitution/tree-counting 值扫描去小写分配

- `if_function::has_if_call`、`has_substitution_fn_call`、`decl_value_has_tree_counting`、`is_css_wide_keyword_value` 在样式值门禁/生产 IACVT 扫描热路径上每值调用：旧实现分别 `to_ascii_lowercase()` 分配整串后 `contains`/线性扫描。
- 改为字节窗口 `eq_ignore_ascii_case` 无分配扫描（保持 ident 前邻边界语义）；`is_css_wide_keyword_value` 改链式 `eq_ignore_ascii_case` 匹配 trim 后关键字。
- 验证：`zero-style-system --lib if_function` 18 项、`tree_counting` 10 项通过；`cargo fmt --all -- --check` 通过；同页探针 K3 `wall 57.4→51.3ms`、`computed 30.8→27.5ms`，大帧 `style_ms ~76.1→65.7ms`；fresh profile bilibili 3 次 `loadMs` 5931 / 6277 / 5909 ms（中位 5931ms，前轮 6103ms）。

## 追加：继承属性填充预计算 canonical 已知表

- `compute_inherited_style_with_quirks` 每元素遍历全部 `known_properties()`，逐项调用 `canonical_property_name` 做字符串判定并再查 `is_inherited`，然后才对每个继承属性查 `cascaded.contains_key`；bilibili 约 1200 元素 × 数百属性，属于纯重复分类。
- 改为 `OnceLock` 预计算 `inherited_canonical_properties()`（canonical 且继承性的已知属性切片），元素循环只保留 `cascaded.contains_key` 查询与 white-space/text-wrap/text-spacing 家族哨。
- 验证：`zero-style-system --lib inherit` 241 项通过；`cargo fmt --all -- --check` 通过；同页探针 K3 `wall 51.3→46.9ms`、`computed 27.5→21.4ms`，大帧 `style_ms ~65.7→63–66ms`；fresh profile bilibili 3 次 `loadMs` 5978 / 5890 / 6209 ms（中位 5978ms，前轮 5931ms，页面变体带内）。

## 追加：自定义属性门控合并单趟扫描

- 第 4 步 gather 前有三项逐元素全表扫描：`no_own_custom`（keys `--` 判定）、`own_zwmt_active`（逐值 `contains("/* zwmt */")`）、`own_typed_registered_active`（注册属性扫描）。bilibili 多数元素无自身 `--` 声明，仍在每次样式计算对全部声明值做 `/* zwmt */` 整串查找并重复遍历 map。
- 合并为对 `cascaded` 单趟循环：仅在键以 `--` 开头时检查 zwmt 标记与注册属性 syntax，普通声明不再付出值扫描；`parent_shareable` 判断不变。
- 验证：`zero-style-system --lib inherit` 241 项、`var` 191 项通过；`cargo fmt --all -- --check` 通过；同页探针 K3 `wall 46.9→46.8ms`、`computed 21.4→21.2ms`（页面变体带内）；fresh profile bilibili 3 次 `loadMs` 5753 / 5797 / 5769 ms（中位 5769ms，前轮 5978ms）。

## 追加：选择器匹配伪类子节点零拷贝与祖先链预过滤去分配

- DFS 细分探针（`ZW_INNERTEXT_STAGE_MS` + 临时落盘，已还原）显示 bilibili 单帧 `dfs elems≈1329 elem_total≈66ms`：候选构建/排序 <1ms，`drain`（逐候选 `matches_selector`）约 33ms；候选总计 21289（universal 9375、univ_hinted 7381、hinted 3409、tagged 876、classes 279），命中率约 20.7%。
- 匹配热路径两类分配：①`:first-child`/`:last-child`/`:nth-child`/`:nth-of-type`/`:empty`/`:has()` 等每次调用 `Document::child_nodes` 克隆整段 `Vec<NodeId>`；②祖先链预过滤 `chain_key_set` 每次 `Rc` 克隆，`compound_impossible_on_chain` 每次 `to_ascii_lowercase` 分配 tag 字符串。
- 新增 `Document::children_slice` 零拷贝借用并在 matcher 伪类/`:has()` 遍历改用；`chain_key_set` 改为借用闭包 `chain_impossible_on_chain`；tag 已小写时直接 `HashSet::contains(&str)`。
- 验证：`zero-style-system --lib matcher` 512 项通过（`test_property_supported_*` 2 项既有基线失败）；`cargo fmt --all -- --check` 通过；同页探针 K3 `wall 46.8→47.2ms`、`match 22.5→22.6ms`（页面变体带内）；fresh profile bilibili 3 次 `loadMs` 5862 / 6060 / 5906 ms（中位 5906ms，els 1177–1223 变体）。

## 追加：脚本批量边界图像子资源并发抓取

- 用临时分段日志（`ZW_SCRIPT_PHASE_LOG`，已还原）拆解导航脚本阶段：`phase_enter scripts=19`，`loop_ms≈3927`、`end_script_batch_ms≈1918`（另一轮 2668ms）。`end_script_batch` 内部 `render_after_deferred_batch` 仅 ~127ms（其中 `render_html` 116ms），但 `after_images` 一步耗时 ~2497ms——`fetch_image_subresources` 对 bilibili 首页 50+ 张图逐个调用同步 `resource_get`（每图阻塞网络往返）串行等待。
- 改为两阶段：逐 URL 完成 CSP/mixed-content/data:/ImageCache/image_source_fetcher/本地文件等同步判定后，把 HTTP 图片请求统一先 `ResourceLoader::shared().submit(...)` 提交并发在途，再按提交序 `recv()` 收结果并解码入表；失败/broken 定谳语义与逐图路径一致。
- 验证：`zero-webview --lib image` 16 项通过（`proxy_mode_decodes_png_correctly` 为既有环境失败：无法启动 image-decoder 进程），`test_reload_html_uses_cached_image_without_refetch` 等图像相关用例通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次 `loadMs` 5140 / 4894 / 5126 ms（中位 5126ms，前轮 5906ms，els 1177–1233 变体）。

## 追加：图像子资源解码轮询与非阻塞收包重叠

- 临时分段计时（已还原）拆解 `fetch_image_subresources`：一轮 `total_ms=876`、`recv_ms=688`、`decode_ms=188`、`decode_n=32`；网络并发行后按 URL 顺序阻塞 `recv()` 再同步解码，解码成本叠加在最后一张图完成之后。
- 收包循环改为 `try_recv()` 非阻塞轮询 32 个接收端：任一图就绪即 `swap_remove` 取出并解码入表，解码与其他图片在途下载重叠；全部未就绪时休眠 1ms 避免忙等，失败/断开与 broken 定谳口径不变。
- 验证：`zero-webview --lib test_reload_html_uses_cached_image_without_refetch` 通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次 `loadMs` 5022 / 4943 / 5006 ms（中位 5006ms，前轮 5126ms，els 1187–1188 稳定）。

## 追加：脚本批量期间图像子资源异步预取重叠

- 批量收尾的图片网络等待仍是主成本：脚本循环 `loop_ms≈1975` 后 `end_script_batch_ms≈1006`，其中 `render_after_deferred_batch` ~123ms，`before_images→after_images` 占 ~832ms（网络 32 图 last-done ~850ms，解码 188ms）。图片由页面脚本经 DOM 变更注入，批量模式此前跳过每次 apply 的图片扫描，直到收尾才提交请求。
- WebView 新增 `batch_image_prefetch: HashMap<fetch_url, mpsc::Receiver<FetchJobResult>>`：`apply_dom_mutations_and_render` 批量臂在拿到新 html 快照后立即 `prefetch_image_subresources_async`（与 `fetch_image_subresources` 同口径的 CSP / mixed-content / data: / ImageCache / image_source_fetcher / 本地文件判定后提交 HTTP 请求，不等待）；`fetch_image_subresources` 优先 `remove` 复用同一在途接收端，未命中才新提交；批量开始/中止/收尾与早退清空残留表。
- 验证：`zero-webview --lib image` 16 项通过（`proxy_mode_decodes_png_correctly` 既有环境失败），`zero-webview --lib script_batch` 通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次 `loadMs` 4220 / 4157 / 4178 ms（中位 4178ms，前轮 5006ms；页面变体 els 1612–2271）。

## 追加：apply 代际 bump 通知改为非阻塞 FIFO 提交

- 脚本阶段临时分段落盘（`ZW_SCRIPT_PHASE_LOG`，已还原）显示 `notify_shim_apply_generation` 在每次有 DOM 变更的 apply 后执行 `__zw_apply_generation_bump`，页面异步回调积压时 `execute_script_direct_bounded` 等满 200ms 才放行：加载期多次 apply 分别等待 182ms、210ms、30ms、76ms，合计约 500ms，期间 renderer 主循环被阻塞。
- `apps/renderer/src/page_scripts.rs` 的 `notify_shim_apply_generation` 改用 `submit_script`（普通 FIFO fire-and-forget）：bump 命令仍按既有提交顺序入队并执行，worker 忙时不再同步等待；导航复位按 seq 清扫滞留命令的语义不变（`bounded_wait_tests` 中滞留补执行与 reset 丢弃钉保持通过）。
- 验证：`zero-renderer --lib page_scripts::` 55 通过、5 项既有基线失败（`finish_page_load_batches_and_dedupes_link_events_p102` 等，同 clean HEAD）；`bounded_wait_tests` 4 项、`page_script_apply_bumps_shim_apply_generation_s34` 通过；`cargo fmt --all -- --check` 通过；fresh profile bilibili 3 次有效 `loadMs` 4008 / 3873 / 3873 ms（中位数 3873ms，前轮 4178ms；els 2097/1622/1801）。

## 追加：外部样式源槽内容未变保留 `Arc` 指针

- 临时诊断（`ZW_HV_DIAG2`，已还原）显示 handle 视图槽在 `SetDomSnapshot` 后频繁无法走 `sync_handle_view_drain` 增量同步：`prev` 槽的 `ceq=0`、`aeq=0`，即外部 CSS/adopted 源 `Arc::ptr_eq` 失配，触发全量 parse+cascade 50-70ms/次。原因是每帧 `SetDomSnapshot` 都调用 `set_active_external_css`/`__zw_adopted_restore`，旧实现无条件 `Arc::from(css)` 新建指针，即使文本完全相同。
- `computed_style_cache.rs` 的 `set_active_external_css`、`set_active_external_css_entries`、`set_active_shadow_css_entries`、`set_active_adopted_css` 改为内容相同保留既有 `Arc`；`entries` 通道仍同步派生 blob（空 entries 清空 blob 的语义保持）。诊断复测中 `ceq=1`、`aeq=1`，`ensure` 开始出现 `branch=sync`（drain 链增量推进）。
- 验证：`zero-engine --lib generation_cache` 13 项通过、`external_css` 2 项通过；`cargo fmt --all -- --check` 通过；rebuild release 通过；fresh profile bilibili 3 次有效 `loadMs` 3944 / 3885 / 3929 ms（中位数 3929ms，前轮 3873ms；els 1914–2223 页面变体，暂未见清晰 load 差）。

## 追加：document.getElementsByTagName 同视图集合缓存

- 临时 `probe_s95`（`target/probe_s95.mjs`，未提交）计数显示装载期 `document.getElementsByTagName('meta')` 被页面脚本（log-reporter / biliMirror 等）反复调用，5 秒窗 139 次累计约 334ms；分段诊断（`__getetbDiag`，已还原）把 114 次调用拆为过滤扫描 43.6ms、集合构建 101.8ms（`_zwMakeCollection` 每次扫描 pending added/removed 并注册 live 集合）。
- `part05.js` 新增 `_zwDocTagCollectionCached(input, htmlCtx)`：键含 `__zw_dom_view_stamp()`、apply 代际、`_zwPAGen`、pending added/removed 长度，键不变时复用过滤后的 live HTMLCollection 对象，变化时整体换代重建（旧集合仍随 `_zwLiveCollections` 保持 live 维护）；`part06.js` 的 document 级 `getElementsByTagName` 优先走该缓存。
- 验证：`zero-engine --lib get_elements_by_tag_name` 7 项、`live_collection` 4 项通过；`cargo fmt --all -- --check` 通过；rebuild release 通过；`probe_s95` 装载期 `getETB` 76.13ms/50 次降至 58.15ms/49 次（5 秒窗 180.02ms/146 次降至 132.63ms/149 次，不同页面变体）；fresh profile bilibili 3 次有效 `loadMs` 3937 / 3906 / 3904 ms（中位数 3906ms，前轮 3929ms；els 1668–2279 页面变体）。

## 追加：移除标记表为空时跳过 `_zwIsRemovedNode` 祖先链走查

- 临时分段计时（`__s95Seg`，已还原）显示 `__zw_set_current_script` 20 次共 46–49ms，其中 `_zwIsRemovedNode` 占 25ms、元素解析占 20ms；装载期多数时刻 `_zwRemovedSels`/`_zwRemovedHandles` 均为空，但每次仍沿 `parentNode` 链走查 4 层代理。
- `part03.js` 新增 `_zwRemovedSelsCount`/`_zwRemovedHandlesCount` 维护（mark/unmark 用 `hasOwnProperty` 防原型键污染、`__zwPa2ClearRemovedTables` 归零）；`_zwIsRemovedNode` 在计数均为 0 时直接返回 false，`_zwIsRemoved` 同步加门。
- 验证：`zero-engine --lib remove` 69 项通过；`cargo fmt --all -- --check` 通过；rebuild release 通过；`probe_s95` 同页 `__zw_set_current_script` 52.65ms/20 次降至 26.03ms/20 次；fresh profile bilibili 3 次有效 `loadMs` 3892 / 3930 / 3879 ms（中位数 3892ms，前轮 3906ms；els 1668–2204 页面变体）。

## 追加：InsertAdjacentText 变更收窄与增量祖先链延迟物化

- 临时诊断（`ZW_HV_DIAG2`，已还原）显示 handle 视图槽在装载期的样式重算占 `ensure` 大头（多次 30–75ms）：`collect_handle_view_changes` 对每条 `InsertAdjacentText` 无条件把目标与父级都加入 changed，bilibili 对 `div.container` 的数千次文本插入导致整个容器子树反复重算；同时 `compute_styles_incremental_cached` 在祖先链缓存命中时对每个命中祖先克隆整份 `ComputedStyle`/`CustomProperties`，且每个 changed 节点重复构建空 `ShadowScopeView`。
- `computed_style_cache.rs` 新增 `_hv_element_is_empty_for_style`（同 `:empty` 匹配语义），`InsertAdjacentText` 只把真实改变空状态的容器（或 textarea 的 `:blank`/`:placeholder-shown`）加入 changed；`style-system/src/lib.rs` 的 `compute_styles_incremental_impl` 延迟到最近命中祖先处一次性物化 parent_style/parent_custom/self.custom_properties，并把 `incremental_shadow_view` 提到循环外构建，保持逐项语义等价。
- 验证：`zero-engine --lib insert_adjacent` 22 项通过、`zero-style-system --lib incremental` 16 项通过；`cargo fmt --all -- --check` 通过；rebuild release 通过；fresh profile bilibili 3 次有效 `loadMs` 4068 / 3914 / 3846 ms（中位数 3914ms，前轮 3892ms；els 1683/2274/1773 页面变体，load 差在波动带内）。

## 追加：handle 视图 drain 记录仅在重放成功后消费

- 临时 `ZW_HV_DIAG2` 日志（已还原）显示装载期 `sync_handle_view_drain` 出现 `sync_fail prev_v`（`prev_v=2439` vs `muts=985`、`prev_v=2252` vs `muts=3`、`prev_v=2614` vs `muts=80`）与 `start_miss recs=0`；旧实现在校验 `prev_v`、逐批 replay 和 pending 应用之前就 `drain(start..)`/`records.clear()`，一旦任一阶段返回 `None`，队列中已发布记录被连同后续批一起丢弃。
- `computed_style_cache.rs` 的 `sync_handle_view_drain` 改为只读克隆衔接链，先完成 `prev_v` 边界校验、逐批 `_hv_apply_drain_slice` 与 pending 重放；全部成功后才加锁移除衔接链末批及其之前前缀，保留 replay 期间并发新发布的记录；失败时原队列不变，由 `DRAIN_RECORDS_CAP` 与 `clear_generation_cache` 兜底。
- 新增 `drain_record_retention_tests::handle_drain_failure_keeps_records_and_success_preserves_newer` 钉测：`prev_v` 越界失败后记录仍在队列，随后合法重放成功消费该链且保留重放期间追加的后续批。
- 验证：`zero-engine --lib computed_style_cache::` 8 项通过；`cargo fmt --all -- --check` 通过；rebuild release 通过；fresh profile bilibili 3 次有效 `loadMs` 3937 / 3947 / 3868 ms（中位数 3937ms，前轮 3914ms；els 2242/1513/2274 页面变体，差异在波动带内）。

## 追加：handle 视图跨 view_gen 复用、同 html 校验复用与非末尾插入/移除局部化

- 临时诊断（`ZW_HV_DIAG2` + `ZW_JS_WORKER_CENSUS` + `ZW_K3_STYLE_PROBE`，均已还原/关闭）显示装载期主耗时在 JS worker 执行：最大 module `src=1,717,221` 的 `ExecuteModule` 中 prelude 14.7ms、transform 19.8ms、V8 执行 572ms；`ResolveAsyncCallback` 2 次合计约 964ms。`sync_handle_view_drain` 失败原因分布为 `back_mismatch`（队列已发布后续新快照而 worker 仍持有旧 html）、`prev_v`（`prev_v=2470` vs `muts=985`、`prev_v=2627` vs `muts=36`）与 `start_miss`（同 html 快照但 drain 代际前进、队列重长）。K3 导航窗内 11 次 `compute_styles` 约 289ms，其中多数来自 handle 视图 `sync_fail` 回退全量 parse+cascade 或同 html 的重复重建；`branch=chain` 仅含 `view_gen` 变化的调用也会被误判必须全量。
- `computed_style_cache.rs` 的 `chain_prev_v` 在 `html`/`drain_gen`/pending 队列同代且无 popover showing、select picker 开态、旧槽 `popover_showing` 为空时忽略 `view_gen` 变化，继续复用 doc/styles 并仅重放新增 pending；`prev_slot` 分支新增同 html 复用：剥离合成伪元素后以 `outer_html` 与当前 `html` 逐字比对（防旧 pending 未落地时带入幻影变更），一致则以该 doc 为基座经 `_hv_apply_drain_slice` 重放当前 pending，不一致/失败回退原记录同步或全量 parse；`ensure_handle_view_slot` 缓存 `pending_from(0)` 结果以支持复用失败时的多次 pending 读取。
- 新增非末尾插入/移除的 handle 视图局部化计划 `_hv_try_plan_insert_mid`/`_hv_try_plan_remove_child`：`force_parent`（`:has`/`:nth-last-*`/容器/树计数）或 textarea/无法判定时走旧父级保守路径；否则仅标记插入新子树（deferred handle）、其后元素兄弟（序位与 `+`/`~`）、受 `:last-child`/`:last-of-type` 影响的旧末兄弟，以及父节点由空变非空/变空时的父级 `:empty`，避免每次中段插入/删除都把父节点整棵子树重算。
- 测试：新增 `mid_insert_remove_incremental_tests` 6 项（中段插入、删除中段/末尾/唯一子、handle 插入/删除、view_gen 链复用），`zero-engine --lib computed_style_cache::` 15 项全部通过；`cargo fmt --all -- --check` 通过；rebuild release 通过。诊断单轮 `loadMs` 2920ms（K3 导航窗 12 次 284.4ms，较 diag1 的 9 次 289ms 无显著下降，剩余 `sync_fail` 全量回退仍是 style 计算主项）。fresh profile bilibili 3 次有效 `loadMs` 3926 / 4225 / 3962 ms（中位数 3962ms，前轮 3937ms；els 2239/1562/2254 页面变体，单轮 4225ms 与波动带内其他轮次接近）；全量 `zero-engine --lib` 4849 passed / 92 failed（失败集含既有查询视图/布局等旧基线项，本次改动面 15 项全绿）。

## 追加：样式表解析缓存与 matcher 索引/零分配热点裁剪

- 阶段诊断（临时 `ZW_HV_DIAG2` / `ZW_INNERTEXT_STAGE_MS`，已还原）测得 393KB 外链 CSS（`target` profile 缓存样本）`Parser::parse_stylesheet` 约 39.0ms、深克隆约 2.8ms；在线路径 `parse_stylesheet_cached` 命中 9,469B 内联表 17 次、937B 表 15 次（各 miss 2 次），外链大表已由既有 `memoized_external_sheet` 记忆化（每次仍克隆约 2.2ms）。`compute_styles_for_doc_full` 全量计算 1,610 元素约 45–89ms，DFS 细分 `walk_ms≈41ms`（24,093 候选 / 4,206 命中）、`cascade+var/shorthand` 至继承前约 15ms（其中 `resolve_var_in_cascaded` 2.9ms、shorthand 展开 1.1ms）、继承与计算值阶段约 8.7ms。K3 `compute_styles` 导航窗 11 次 246.9ms，其中 `match_ms` 10.9–17.9ms/次。
- `pipeline/mod.rs` 新增线程局部 `parse_stylesheet_cached`（无 `@mixin` 路径，按文本逐字节相等命中、条目数/文本字节双上限、返回 AST 克隆避免跨调用共享可变状态）；实测在线命中 2 张内联表，首次解析后后续全量/帧重建免重复 parse。新增 `parsed_stylesheet_cache_hits_and_isolates_clones` 单测验证命中与克隆隔离。
- `style-system/src/matcher/mod.rs`：① `matches_nth_of_type`/`matches_nth_last_of_type`/`is_first_of_type`/`is_last_of_type` 改用 `element_local_name` 借用 + `eq_ignore_ascii_case`，移除逐兄弟 `to_ascii_lowercase` String 分配；② 索引构建跳过直接含 `:hover`/`:active`/`:focus-visible`/`:autofill`/`-webkit-autofill` 等永不匹配伪类的选择器（`:not(:hover)` 等参数内形态保留，精确匹配语义不变）；③ `fill_media_hits` 将本轮未命中的 `@media` 块从 `walk_ris` 剔除，免每元素查表；④ 伪元素尾选择器仅入伪元素镜像桶，不再白入常规主桶（常规 `matches_selector` 对伪元素尾恒 false）。`index_buckets` 形状断言同步更新并新增 hover 排除、media 剪枝等价两项差分测试。
- 验证：`zero-style-system --lib index_buckets` 10 项通过；全量 `zero-style-system --lib` 3225 passed / 5 failed（5 项为既有属性支持/初值表基线失败）；`zero-engine --lib computed_style_cache::` 15 项通过；`parsed_stylesheet_cache_hits_and_isolates_clones` 通过；`cargo fmt --all -- --check` 通过；rebuild release 通过。诊断单轮 K3 导航窗 11 次 233.4ms（较前测 246.9ms，`match_ms` 降至 5.7–14ms），`loadMs` 2767ms（循环页变体与负载波动，仅作趋势参考）。fresh profile bilibili 3 次有效 `loadMs` 3929 / 4201 / 3911 ms（中位数 3929ms，前轮 3962ms，首轮 invalid 后脚本重试；els 1576/1576/1960）。

## 追加：`:root`/`:scope` 根专属桶与 computed color 族 IACVT 精确查表

- 复测 `probe_pre` 显示上一批 matcher 优化后装载期宿主回调总耗时已由 506.8ms 降至 379.2ms：`__zw_getBoundingClientRect` 230.0ms/136 次降至 113.4ms/90 次（max 95.7ms），`__zw_get_computed_style_by_handle` 81.8ms/6 次降至 46.8ms/6 次；当前最高项转为 gBCR 113.4ms 与事件派发合计约 107ms，`__zw_set_current_script` 26.3ms/16 次。
- `matcher/mod.rs` 新增 `RuleListBuckets.root_only` 桶：右端复合直接含 `:root`/`:scope` 的选择器仅对 `is_root_element` 元素投候选（旧路径落入 universal 桶，被每元素枚举；bilibili CSS 中 `:root{--...}` 主题变量规则约 7 条）；`element_candidates_inner` 只在根元素追加该桶，主桶与伪元素镜像桶同步排序。新增 `root_only_selectors_bucket_matches_root_and_skips_others` 差分/桶域测试。
- `style-system/src/lib.rs` 的 computed 阶段 color 族 IACVT 复裁站（4.9）旧实现对 `resolved_cascaded` 全量属性逐项 `cascaded.get` + 白名单过滤，实际只消费 `color`/`background-color` 两键；改为直接迭代这两个键并按需移除，删除每次全量/增量元素计算的数十次无效 HashMap 查找与临时 `Vec<String>`。
- 验证：`zero-style-system --lib index_buckets` 11 项通过；全量 `zero-style-system --lib` 3226 passed / 5 failed（既有属性支持/初值表基线失败）；`cargo fmt --all -- --check` 通过；rebuild release 通过；fresh profile bilibili 3 次有效 `loadMs` 3945 / 3645 / 3849 ms（中位数 3849ms，前轮 3929ms；els 1668/2227/2236，单轮 3645ms 偏低与网络波动相关）。

## 追加：首次导航复用 bootstrap pristine 上下文跳过 17MB shim 重装

- 临时 `ResetDocumentState` 分段计时（已还原）显示复位 98ms 中 `sandbox.execute(generate_js_dom_shim())` 占 95.3ms（`reset_context` 0.2ms、counter-plugin 1.1ms）；曾试 V8 代码缓存（已还原），缓存命中（1.95MB、rejected=false）后顶层执行仍约 95ms，确认瓶颈是 17MB shim 顶层执行而非解析。
- `apps/renderer/src/js_worker.rs` 新增 `command_dirties_document_context` 与 `document_context_pristine` 状态：bootstrap 后未执行非空页面脚本/快照（空 Execute、配置类命令与无可执行页面回调的 ResolveAsyncCallback 不弄脏）时，`ResetDocumentState` 跳过 `reset_context` 与 shim/counter-plugin/video facade 重装，保留 bootstrap 的 shim/原生绑定，首个快照走既有同代 refresh 快路；任何 Execute(非空)/ExecuteModule/AutomationEval/SetDomSnapshot/DispatchIndexedDbConnectionEvent 后恢复完整复位，复位臂结束重置为 `true`（新文档 pristine 起点）。
- 验证：定向 `renderer_js_worker_reset_document_state_clears_handle_selector_map` 通过；`zero-renderer --lib js_worker::tests` 116 passed / 8 failed（抽查 `resolve_batch_drain_preserves_order_and_keeps_aside_command_p103` 在 f01f5182d clean HEAD 上复现同一 `__zwtid:1` 前置噪声，属既有基线）；`cargo fmt --all -- --check` 通过；rebuild release 通过。
- `ZW_JS_WORKER_CENSUS` 单轮实测 `ResetDocumentState` arm `elapsed_ms` 96→0（总 t=0ms，shim 重装消失）；fresh profile bilibili 3 次有效 `loadMs` 3918 / 3920 / 3939 ms（中位数 3920ms，前轮 3945 / 3645 / 3849 中位 3849ms；els 1775/1622/1576、req 188/171/165，页面变体与网络波动主导跨轮差，census 消减为确定证据）。

## 追加：getElementsByTagName 同视图缓存去掉 pending/计数键

- `probe_s95`（5 秒窗）显示 `document.getElementsByTagName` 133 次 138.6ms，其中 `'meta'` 128 次，前载窗 49 次 62.5ms；旧 `_zwDocTagCollectionCached` 键包含视图戳全串（含 host mutations count，每次 JS 变异改变）、`_zwPAGen`、pending added/removed 长度，导致 bilibili 装载期页面脚本反复调用 `gETB('meta')` 时频繁换代，重建过滤数组并新建 live 集合登记进 `_zwLiveCollections`。
- `part05.js` 的 `_zwDocTagCollectionCached` 键收窄为视图戳身份四元组（epoch/ptr/drain/view_gen，去掉 mutation count）加 `_zwApplyGeneration`；同视图 JS 变异期间的成员增删由既有 `_zwHCLiveInvalidate` 对 live 集合维护，保留 apply 代际换代边界。
- 验证：`zero-engine --lib get_elements_by_tag_name` 7 项通过、`live_collection` 4 项通过、`htmlcollection` 4 项通过；shim 按装配序拼接 + `node --check target/shim_check.js` 通过；rebuild release 通过。
- `probe_s95` 单轮（els 1668→1838 页面变体）：`getETB` 138.6ms/133 次→77.9ms/151 次，前载 49 次 62.5→42.5ms。fresh profile bilibili 3 次有效 `loadMs` 3852 / 3811 / 3658 ms（中位数 3811ms，前轮 3918 / 3920 / 3939 中位 3920ms；els 1985/2248/1962、req 187/188/177，页面体量更大且网络波动主导，probe 回调消减为确定证据）。

## 追加：currentScript 单脚本选择器与 DPU 模板快判复用原生已解析 DOM 源

- 临时分段计时（`__s95Seg`，已还原）显示 `__zw_set_current_script` 20 次共 21.6ms 中 resolve 段占 20.65ms、其中 `__zw_query_all('script')` 占 20.28ms：renderer 页面脚本路径未 stamp 解析期序表，每个 classic 脚本调 host `__zw_query_all('script')`，而 `with_query_view_doc_attr_fresh` 按 SetDomSnapshot 的 view_gen 换代每次重 parse 170KB HTML。仅改 `__zw_script_selector_at` 原生 DOM 快速路径后，解析成本转移到 `_dpuEnsureCollected` 的 `__zw_query_all('template')` 快判（`dpuBefore` 0.5→18ms），总体未降。
- `js_dom_bridge.rs` 新增 `script_selector_at_doc_cached(doc, ctx, index)`：与 `query_all_selector_list_doc_cached` 同源同序（`query_selector_all("script")` + 单项 `unique_selector_for_node_ctx` + `adopt_normalized_report`），只算当前下标脚本的选择器。`callbacks.rs` 注册 `__zw_script_selector_at`（pending 为空且 v8 原生 DOM 源在场时经 `dom_bindings::with_native_dom` 复用 worker 快照换代已解析 Document，否则回落视图查询）与 `__zw_has_template_fast`（pending 空时在原生 DOM 源上查 `<template>` 存在性，返回 `"1"/"0"`，否则空串回落）。`dom_bindings/mod.rs` 暴露 `pub(crate) fn with_native_dom`。`part06.js` 的 `__zw_set_current_script` 无解析期序表分支优先走 `__zw_script_selector_at`（缺失回落旧 `__zw_query_all`）；`part15c-dpu.js` 的 `_dpuEnsureCollected` 先问 `__zw_has_template_fast`，`'0'` 空队列早返、`'1'` 走完整收集、空串回落 `__zw_query_all('template')`。
- 验证：`zero-engine --lib template` 23 passed / 1 failed（`test_template_clone_checkbox_activation_r155` 为既有基线，实测 `acts:2` 期望 1，clean HEAD 同形）；shim 按装配序拼接 + `node --check target/shim_check.js` 通过；`cargo fmt --all -- --check` 通过；rebuild release 通过。
- `probe_s95` 单轮（els 1674）：`setCur` 26ms/20 次→7.8ms/20 次，`dpuBefore` 0.4ms（中间态 18ms 消失），`queryAll` 3.7→4.5ms。fresh profile bilibili 3 次有效 `loadMs` 3555 / 3605 / 3648 ms（中位数 3605ms，前轮 3852 / 3811 / 3658 中位 3811ms；els 2237/1566/1669、req 191/172/174，页面变体与网络波动仍有影响，probe 的 currentScript/DPU 回调消减与中位下降一致）。

## 追加：handle 视图槽结构突变局部化与 renderer 侧正置表发布

- 临时分段诊断（`ZW_RECT_DIAG`，已还原）显示 bilibili 装载期 handle 视图槽增量计划三大退化源：① renderer worker 线程从未发布 forward handle 表（`publish_forward_handle_map` 仅 webview 调用），视图重建时既有 handle 预解析恒落空；② `InsertBefore`/`InsertBeforeByHandle` 的 `ref_selector` 实际是 `__n1048` 这类 handle 字面串（shim 对 createElement 产物填 handle），旧代码按 CSS 选择器查恒 miss → 父容器整棵子树入 changed（div#67880 1184 节点单次 ~57ms）；③ 同批前序插入使 `RemoveChildAt` 在旧视图越界（`idx=18 len=17`），fallback 同样把父容器整棵推入 changed。
- `computed_style_cache.rs`：新增 `pending_view_handle_refs`/`prepopulate_view_handles`（OnHandle 变体之外补齐结构突变引用的 parent/child/ref handle，HashSet 线性去重替代 O(n²) `Vec::contains`，三处旧预植块统一走该函数）；新增 `resolve_ref_node`（`__n` 前缀走 `nodes` 表、其余按选择器）供 InsertBefore 族解析参考节点；`HandleViewChangeSet` 新增 `deferred_inserts`/`deferred_insert_old_tails`/`deferred_remove_checks`——ref 为批内新建 handle 或 `RemoveChildAt` 旧视图越界时不再标脏父容器，apply 后按最终子序定位：插入只重算新子树 + 后续元素兄弟 + 旧末元素快照（旧 `:last-child`/各 tag `:last-of-type` 失配者），移除按新旧子序比对只标真实移除/移位者并回填 `removed`。
- `js_worker.rs`：worker 启动时 `publish_forward_handle_map(Some(handle_selector_map))`——runtime apply 路径 merge 的同一 Arc，worker 线程视图槽预解析自此可命中既有 handle。
- 验证：`zero-engine --lib computed_style_cache` 19 项通过（新增 `deferred_insert_with_unresolved_ref_handle_matches_full_without_parent_dirty`、`deferred_remove_child_at_out_of_old_range_matches_full_without_parent_dirty` 两个全量逐位对照钉测）；`s421`/`s423` pending rect 4 项通过；`cargo fmt --all -- --check` 通过；release 重建通过。
- `probe_pre` 单轮（els 1662）：`gBCR` 230.2ms/136 次、`gCS handle` 68.5ms/6 次，与基线（223.7/80.7）同噪声带——bilibili 装载期 pending 视图最大成本是 `SetInnerHtmlOnHandle` 整容器替换（1184 节点新子树样式计算，属必要工作），本刀消除的是其余结构突变的父容器级联放大。fresh profile bilibili 6 样本 `loadMs` 3591–4306ms（中位 ~3818ms，历史同码带 3658–3991ms，无归因回归）。下一热点：页面 JS 运行时（ExecuteModule 594ms + ResolveAsyncCallback 批次 ~1.5s，V8 `--prof` 76% tick 在原生代码）。

## 追加：页面 JS 运行时的 V8 tick 函数名级归因（ perf-mem 工具化 + 热点清单）

- 方法：`ZW_V8_FLAGS="--prof --logfile=<abs> --prof-sampling-interval=200 --log-api"` 跑 `probe_pre` 6s（`--log-api` 本构建未编入、采样密度 flag 未生效，290 tick）。自写解析器（`target/js_prof_map.cjs`，未提交工具，同 `probe_pre` 形制）把 `code-creation`/`code-move` 建地址→函数名区间，映射 `tick` 行 vm_state=0（JS）且带栈帧的 238 tick（`node --prof-process` 因版本不匹配只解析出 11 个 JS tick；vm_state 分布证明先前「76% tick 在原生代码」实为 **JS 状态下命中内嵌 builtin/解释器地址**，即真实 JS 执行，而非自有 Rust 绑定）。
- 函数名级 any-frame 计数（238 tick 样本）：页面 bundle（`:222` 系 `se`/`P.j.update`/`g`/`U`/`C`/`B`/`D`/`O`/`N`，Vue 运行时+业务）≈340；tslib/async glue `fulfilled` 103；shim `run` 67（归属待定）；shim `_zwFilterByTagNameNS` 62；IO shim `_compute`/`_io_rectFromSel`/`_zwLayoutRectTrap`/`_zwDocAllElements` ≈90；元素代理陷阱 `get`/`set`+`_zwTrapGetBodyRef` ≈78；`__zwResolveCallback` 41；fetch wire `_zwParseWire`/`_makeResponseFromWire` ≈15。top-of-stack 前列：匿名 wrapper 23、`IO._compute` 16、`_zwTrapGetBodyRef` 14、`_io_rectFromSel` 17、`_zwLayoutRectTrap` 10（注：probe_pre 自身的 `__zw_*` 包装器也入了采样，量级 ~25 tick）。
- 归因结论：~1.5s「页面 JS」= ①页面 bundle 自身执行（Chrome 同样支付）；②**每次 DOM 操作的 shim 代理陷阱/过滤税**（`_zwFilterByTagNameNS`、`_zwTrapGetBodyRef`、get/set 陷阱、IO shim 每 target 逐个 gBCR）——这是与 Chrome 差距中可优化部分；③timer/fetch 异步续体 glue。code-creation 名内 `:A:B` 位置语义未解（与装配行号/脚本 id 均不符），函数名级已足够定位下一轮优化面：元素代理 `get` 陷阱与 `_zwTrapGetBodyRef` 回落链、`_zwFilterByTagNameNS` 主循环（payload 表命中时仍逐元素 4 项代际比较 + 2 次 `map.has`）、IO `_compute` 每 target 重读 root rect。
- 工具化沉淀：`ZW_V8_FLAGS` 直透 V8 flags 已可用；`--log-api`/采样密度调参在本 v8 crate 构建无效，后续函数级计时须走 shim/绑定侧 env 门控计数器（勿再依赖 `--prof` 采样密度）。

## 追加：IO root rect 每派发一次与 gETB 主循环代际校验外提

- 按上轮函数名级归因落地两项低风险 shim 税优化：① `IntersectionObserver._compute` 增加可选 `_rootBase` 参数，`_schedule` 每次派发微任务预读 root rect 一次逐 target 传入（同微任务内 DOM/布局不可变；旧实现每 target 一次 gBCR/innerWidth 读，rootSel 观察器逐 target 付 host 往返）；② `_zwFilterByTagNameNS` 主循环的 payload 表代际校验（逐元素 4 项比较 ×2 表 + `typeof` 函数读，采样 62 tick 主税）外提为批前单次 `_fCacheOk` 布尔，失效时逐元素回落 proxy 读语义不变。元素代理 `get` 陷阱已经 T79/刀k233 多轮优化（内部键顶部短路、per-proxy 方法 memo、收养版本号缓存），本轮不动。
- 验证：`zero-engine --lib get_elements_by_tag_name` 7 项、`live_collection` 4 项、`intersection` 5 项通过；shim 装配 + `node --check` 通过；`cargo fmt --all -- --check` 通过；release 重建通过。`probe_pre` 单轮（els 2240）gBCR 224.8ms/145 与基线同带——bilibili IO 用默认 viewport root，③ 的 rootSel 收益在其页面不显现，JS 内循环收益不进宿主回调统计。
- 基准 A/B（文件交换法，不用 stash）：新代码两批 6 样本 3832–4126（中位 ~4061），旧代码同窗口批 4032/4039/4117（中位 4039）——高段为环境漂移（DCL 501–549 稳定、req 179–203 同涨），改动无回归亦无可测 loadMs 收益；两项为逻辑严格减负，WPT 导入面（gETB 家族/IO rootMargin 等 16 项）全绿兜底。元素代理陷阱税（~78 tick）留待 env 门控计数器量化后再动。

## 追加：worker 快照换代 DOM 源刷新惰性化（defer + 读前刷新）

- 时间线定谳（当前 HEAD census + `ZW_MODULE_TIMING` 基准轮）：DCL→load 2458ms ≈ worker JS 链 1807ms（模块 660 + 异步续体 1037 + Execute 110）+ 渲染帧 150ms；装载期 `SetDomSnapshot` 臂 ~10 次 × 15-20ms，其中 `refresh_worker_native_dom_source` 每代全量 re-parse 170KB HTML。
- `dom_bindings` 新增惰性刷新：`defer_dom_source_refresh(html)` 只登记文本（thread_local `PENDING_DOM_HTML`），`gc::with_dom`/`with_dom_mut` 入口消费登记并 parse 换入——两次换代间无原生绑定读时零 parse 成本，有读时读前刷新（与 eager 逐位一致）；`reset_native_state` 与 `install_dom_bindings_from_html` 清登记（复位后读 None 旧行为保持 / 装入同 HTML 免双 parse）。renderer `refresh_worker_native_dom_source` 同代际臂改走 defer，kill-switch `ZW_DOM_LAZY_REFRESH=0` 回退 eager（工厂单读）。
- 验证：`zero-engine --lib lazy_refresh` 2 项钉测（defer 后读前刷新内容更新 / reset 清空登记）通过；gETB 7 + live_collection 4 + current_script 系定向通过；fmt --check 通过；release 重建通过。bench A/B（同窗口文件交换）：新 4002/4091/4212 vs 旧 3999/4083/4126——统计相同（节实 ~10×15ms parse 被噪声淹没；worker 臂耗时确降，模块/子资源相位后续可用 census 复核）。tab_js_worker 同型路径未接线（挂账，bilibili 走 renderer 不受影响）。
- 提交陷阱沉淀：①PowerShell `>` 重定向按宿主编码重写（`git show > file` 得到的是 UTF-16 重编码而非 blob 原字节，byte 级比对必须 `cmd /c` 或 node 读）；②rustfmt `newline_style=Auto` 在 Windows 把本仓 LF 源文件写成 CRLF——fmt 后过 LF 归一再提交（本轮 gc.rs 608 行假 diff 根因）。

## 追加：伪类键化实施计划（WithVars → bilibili On 的最后一刀，挂账细节定谳）

- 已验证事实：bilibili 主 CSS 伪类面 = `:hover` 156（恒不匹配，R 索引跳过门）、`:active` 39（同门）、`:focus` 20（.focus() 桥 per-pass 冻结）、`:root` 20（位置/状态无关）、`:not()` 35（参数递归 attr/class 安全域）、`:last-child` 11 / `:first-child` 4 / `:nth-*()` 86（兄弟位次）、`:visited` 3（per-pass 冻结）、`:focus-visible` / `-webkit-autofill` / `:target`（同恒不匹配或 per-pass 冻结）。无 `:has()`、无 `@property`、无 `attr()` 函数值。
- 实施步骤（全部改动面在 `crates/style-system/src/lib.rs`，其他文件零改动）：
  1. `rules_var_key_safe` 谓词 `Simple(name)` 臂白名单扩展：`"root"` + `"hover"|"active"|"focus-visible"|"autofill"|"-webkit-autofill"`（恒不匹配集）+ `"focus"|"visited"|"target"`（per-pass 冻结集）——`:lang`（lang 属性键外）、`:empty`（子树依赖）、`:first-child` 等位次族不入此白名单（另由 sibling_pos 入键闭合）。
  2. `StyleKey` 增 `sibling_pos: (u32, u32)` 字段（Base 恒 `(0,0)`，派生 Eq/Hash 兼容历史键）+ `from_element_with_attrs(e, names, pos, parent, unkeyed)` 构造器（pos 由调用方按位次伪类门计算）。
  3. 新增 `stylesheet_has_positional_pseudo(stylesheets) -> bool`：Simple 位次族名 + `NthChild`/`NthLastChild`/`NthOfType`/`NthLastOfType`/`NthChildOf` 专用变体 + `:not/:is/:where` 参数递归。
  4. `resolve_style_key_mode` 增 `var_eligible: bool` 参数（= `!tree_counting && !random && scope_fn_tables.is_empty() && registered_properties.is_empty() && js_registered_properties_snapshot().is_empty()`）——WithAttrs 优先，WithVars 次之（`var_eligible && rules_var_key_safe`），否则 Off。
  5. `compute_styles_recursive` 签名 `cache_safe: bool` → `key_mode: StyleKeyCacheMode` + `key_attr_names: Option<&HashSet<String>>` + `sibling_pos_in_key: bool` 三参数穿透（4 个调用点：全量 1113、增量 1494、shadow 子树 2652、slot 子树 2704）；`WithAttrs | WithVars` 臂构造时 `sibling_pos_in_key` 为 true 则计算 `(元素序, 同类型序)` 调 `set_sibling_pos`。
  6. 全量路径（1070 区）与增量路径（`build_incremental_sheet_analysis` + `IncrementalSheetAnalysis` 结构体）计算 `var_eligible`/`sibling_pos_in_key`/`style_key_attr_names` 三值下行。
  7. kill-switch `ZW_STYLE_KEY_ATTR=0` 全模式回退两态。
- 验证面：S11 现有钉测 + 新增 WithVars 6 项（谓词域含 :root/:hover/:focus/:visited 白名单、模式门、`:root{--c}` 解析、`data-t` 覆写分键、内联 `style='--c'` 祖先分键、兄弟位次伪类页 first-child 不串色 + sibling_pos 命中）；bilibili K3 probe `style_cache_hit` 预期 55 → 数千（首个 bilibili On 判定）；bench_batch 3 + A/B 文件交换。
- 补丁方法教训（本轮反复失败根因）：PS 内联 `node -e` 多行模板字符串含反引号/中文/`&` 均脆弱——大块 Rust 代码改动写 `.cjs` 补丁脚本文件（文本 → 字节 → 字符集 → 拼接），或直接用 edit 工具逐 edit 块走；避免 PS 内联多行 JS。

## 追加：WithVars 模式（var() 页键化）——bilibili 仍 Off 的第二门定谳（:hover/兄弟位次伪类）

- 实施：`StyleKeyCacheMode::WithVars`——在 WithAttrs 键域（引用属性名 ∪ style ∪ presentational 入键 + 父键链）上放开声明域（`--*` 声明与 `var()` 值）。正确性论证入档：声明匹配 = f(元素身份键)，custom props 求值 = f(自身匹配声明 + 祖先求值态)——祖先求值态随祖先键递归携带，键链闭合全部输入。启用门 = tree-counting/random/scope_fn 排除 + **注册表双空**（CSS `@property` 构建集 + JS `CSS.registerProperty` k285 镜像快照均空——注册属性引入键外初始值/继承语义）；`attr()` 函数值保守排除。谓词 `rules_var_key_safe`：选择器域同 attr 门（逻辑伪类参数递归）+ 命名伪类白名单（仅 `:root`——位置/状态无关；:hover 态、:first-child/:nth-* 兄弟位次、:lang 键外均排除）。
- 验证：`zero-style-system --lib attr_style_key` 6 项（原 3 + var 谓词域/模式门/`:root`+`--c` 解析、`data-t` 子树覆写分键、内联 `style='--c:...'` 祖先分键全不串色）；全量 3232 passed / 5 failed（既有基线同数）；engine `computed_style` 183、`var` 65 通过；release 重建；bilibili probe 完整加载（els 2070）。
- **bilibili 第二门定谳**：主 CSS `:hover` 156 处（态键外）、`:last-child` 11 + `:first-child` 4（兄弟位次键外）→ 谓词排除 → 仍 Off（`style_cache_hit` 55 不动）。解 blocked 链：attr ✓（上轮）→ var ✓（本轮）→ **伪类态/兄弟位次键化**（:hover 需 state 粒度键或「per-pass 缓存下 state 常量」的引擎语义论证——per-pass style_cache 内 hover 恒定、状态变化经 settle 触发新 pass 时天然安全，但需核实引擎 hover 变更确实触发重算 pass；兄弟位次可经「sheets 含兄弟位次伪类时 own-sibling-index 入键」条件化，代价是同构兄弟不共享键）。两刀均为独立可评估项，挂账。WithVars 本身对无 hover/位次伪类的 var() 页（设计系统类站点常见形态）是真实解锁。

## 追加：WithVars 键化完整落地 + bilibili S11 根因定谳（兄弟组合器根本性排除）

- 实施：①谓词 `Simple(name)` 白名单扩展（恒不匹配集 hover/active/focus-visible/autofill/-webkit-autofill + per-pass 冻结态 focus/visited/target + 兄弟位次族 first-child/last-child/only-child/first-of-type/last-of-type/only-of-type）②专用 Nth* 变体白名单（`NthChild`/`NthLastChild`/`NthOfType`/`NthLastOfType`——此前落入 `_ => return false` 未知臂）③`PseudoElement(_)` 入安全域（伪元素样式经 `attach_pseudo_elements` 独立收集缓存，不影响主元素 StyleKey 缓存正确性）④`StyleKey` 增 `sibling_pos: (u32, u32)` 字段 + `from_element_with_attrs` 增 `pos` 参数 ⑤`stylesheet_has_positional_pseudo` 判定器 ⑥`resolve_style_key_mode` 增 `var_eligible` 参数（= shared_clean + registered_properties 双空）⑦`compute_styles_recursive` 增 `sibling_pos_in_key` 参数穿透 4 个调用点 ⑧全量/增量路径 `sibling_pos_in_key` 下行。
- 验证：`zero-style-system --lib attr_style_key` 6 项全绿；全量 3232 passed / 5 failed（既有基线同数）；engine `computed_style` 183 项通过；release 重建。
- **bilibili S11 根因定谳**：CSS 含 **175 个 `+` 相邻兄弟组合器** + **4 个 `~` 通用兄弟组合器**——StyleKey 键（tag/class/id/attrs/父链）不含兄弟元素身份，`+`/`~` 引入前驱兄弟匹配依赖 → 同位置同身份键碰撞（div+div 实锤 R3804）→ **根本性排除**，不可通过白名单/键组件增量修复。所有放宽轮次（WithAttrs/WithVars/positional/PseudoElement）对 bilibili 均 Off（`style_cache_hit` 55 恒定），对其他无兄弟组合器页面是逐层真实解锁。bilibili style 税（40-105ms/帧）的正确解法是**帧间样式复用**（上一帧 styles → 下一帧增量 cascade，跳过全量 match+cascade）——这是帧相位大刀，挂账。

## 追加：帧间增量样式复用架构分析与实施路径（帧相位大刀设计稿）

- 当前架构：`BudgetedRenderSession` 状态机 Pending→Parse→Style→Layout→Paint→Done，每次 HTML 快照变化创建新 session，Parse 步 fresh-`parse_html`，Style 步 `compute_styles`（match+cascade 全量）。bilibili 装载期 ~7 帧 × style 40-105ms ≈ 300-700ms。
- 数据流：JS 脚本执行 → mutations 积累 → drain → `apply_recorded_mutations` 到 live DOM → HTML 序列化快照更新 → 新 `BudgetedRenderSession`（fresh-parse 全帧）。`publish_gcs_drain_record(old_html, new_html, mutations)` 已在 drain 站发布链式记录——gCS 代际缓存消费方（`try_sync_with_drain_record`）已实现同型增量推进。
- 最小实施路径（复用 gCS 模式）：①`advance_budgeted_render` Parse 步检查 drain record 链——若 old_html 匹配上一帧 HTML 且 new_html 匹配当前 session.html，则复用 `self.cached_doc` + `self.cached_styles` + `self.cached_stylesheets`，经 `apply_dom_mutations_view` + `compute_styles_incremental_cached` 增量推进，跳过 fresh-parse + 全量 match+cascade；②record 断链/样式表脏/树突变失败 → 回退全量（当前行为）；③完成臂写回 `cached_doc`/`cached_styles`/drain record（闭环）。
- 关键正确性面：①drain record 的 mutations 与 HTML 序列化一致（`publish_gcs_drain_record` 由 `apply_recorded_mutations` 同点发布，序一致性由 applier 权威保障）；②NodeIds 跨 parse 代不稳定 → StyleKey 的 NodeId 无关性使 `PERSISTED_STYLE_SYSTEM` CascadeCache 跨代命中（已验证），但 `cached_doc` 的 NodeIds 必须与增量 cascade 的 changed 集 NodeIds 一致——增量路径不经 fresh-parse，NodeIds 自然稳定；③`inject_pseudo_text_nodes`/`apply_intrinsic_size_overrides`/动画时钟注册需在增量路径同样执行。
- 预期收益：bilibili 装载期 style 40-105ms/帧 → 增量 cascade 变更子树 5-15ms/帧，节约 300-600ms；稳态帧（懒加载/轮播）同型收益。
- 实施量评估：AsyncPageLoad 状态机 + BudgetedRenderSession Parse/Style 步改造 + drain record 管线接线 + 回退兜底 + WPT 全量回归，约 2-3 天多文件架构刀。

## 追加：S11 元素样式键缓存键域放宽（WithAttrs）——bilibili 判 Off 的量化定谳

- 动机：装载期/稳态帧 style 40-105ms/帧，cascade 缓存已 100% 命中（k3 `ch≈1704 cm=0`）而元素样式键缓存 `style_cache_hit=0`——`stylesheet_cache_safe` 因属性选择器整表禁用。实施 `StyleKeyCacheMode` 三态（Off/Base/WithAttrs）：Base 不安全但放宽谓词（属性选择器 + `:not/:is/:where` 参数内 attr 门）安全时启用 WithAttrs——StyleKey 增 `attrs: Vec<(name,value)>` 字段（键域属性名 = 样式表属性选择器引用名 ∪ `style` ∪ presentational 17 属性集，排除 class/id 独立字段；排序后入键，Base 模式恒空与历史键逐位一致）。父链经 `parent_key` 递归携带祖先属性值；兄弟组合器/伪类（态+兄弟位次）/伪元素/`--*`/`var()`/cq/@container 排除域逐位维持。kill-switch `ZW_STYLE_KEY_ATTR=0`。
- 验证：`zero-style-system --lib attr_style_key` 3 项（谓词域/模式判定/同构异属性值分键不串色 + 同值跨子树复用 + 伪类页 Off 兜底不串位次）；全量 3229 passed / 5 failed（既有基线同数）；engine `computed_style` 183 项通过；fmt --check 通过；release 重建通过。
- **bilibili 判 Off 定谳**：`ZW_K3_STYLE_PROBE` 实测 style_cache_hit 仅 55（UA 兜底量级）——根因是 bilibili 主 CSS 含 **1039 处 var() 与 248 条 `--*` 自定义属性声明**，`rules_attr_key_safe` 声明域排除（var 解析依赖继承 custom props，键链不闭合）→ 全表 Off，属性放宽对 bilibili 无效（bench 3 样本 3961-4484 同噪声带，预期内）。attr 放宽对无 var 的属性选择器页（WPT attr 族等）是真实解锁。**后续大刀挂账**：var() 页键化需把「祖先 custom props 求值态」入键（如祖先链 custom-props 哈希随 StyleKey 链累积）——`@property` 注册/JS inline `--x` 写改链面正确性评估量大，非本轮范围。

## 追加：ExecuteModule 三段侧信道与代理载体体量化（浏览器侧可优化空间定谳）

- `js_worker.rs` 新增 `ZW_MODULE_TIMING` 侧信道（P105 `ZW_EXEC_TIMING` 同形制，env 未设零开销）：`execute_module_in_sandbox` 三段（prelude / transform / V8 顶层执行）逐模块落一行。实测（bilibili 6s）：3 模块合计 prelude 15.6ms + transform 20.1ms + **exec 640ms**——1.7MB laputa 模块 560.6ms exec 中浏览器侧可优化仅 prelude/transform 35ms，其余为页面代码本体执行；131B vite 探针模块 `import.meta.url;import("_").catch(()=>1)` exec **95ms**＝动态导入裸说明符未命中路径（`__zwImportMapResolve` miss 链），为确认的浏览器侧优化点（快速失败缓存，预计 −90ms）。
- 代理载体体（临时 1/64 采样直方图，已还原）：get 陷阱入口 **953k 读**，`_zwTrapGetBodyRef` 载体体 **35k 次调用**、采样均 ~15µs ⇒ 总量 **~0.5s**，且时间**均匀分布**在数十个属性上（per-prop 直方图 top 仅 firstChild/nextSibling 2ms、其余 ≤1ms）——非单点属性可快路化，是逐属性顺序分支链（数千 StrictEqual）的一次性合成税；既有 memo 只缓存 `typeof==='function'` 产物，值面逐读现算。结构性解法（branch-chain 跳转表化 / 值面 memo 语义安全域 / 页面直通 native 绑定）均为大刀，挂账账本。
- 归因定谳：~1.5s「页面 JS 运行时」中浏览器侧可直接优化 ≈ 0.1s 量级（vite import 未命中 95ms + module prelude/transform 35ms + resolve glue 尾差）；其余为页面代码本体执行与一次性合成税——逼近 Chrome 的剩余路径在①动态导入未命中快速失败，②合成税的架构级方案（账本项），③渲染管线帧与网络相位。

## 追加：vite 首模块 75-95ms 定谳为微任务检查点排空——动态导入快速失败证伪

- 假设检验（临时 bootstrap 逐形状计时，已还原）：ASG 声明/`next()`、三级 promise 链、首次宿主回调、`new Function` 在 isolate 首用均 ~0-6ms——bootstrap 预热假设证伪。继而本地 HTML 逐形状二分（`target/vt/*.html`，同 131B 内容逐项拆分，`ZW_MODULE_TIMING` 读数）：完整 vite 形状 10.3ms、仅 `import("_").catch()` 10.0ms、仅 `async function* g(){}` 0.4ms、仅 `import.meta.url` 0.6ms、空模块 0.4ms——首模块三段 execute 内**不存在** 75-95ms 的导入/编译成本。
- 定谳：bilibili 首模块 exec 75-95ms ＝ 该模块是页面首个 module script，`sandbox.execute` 返回前的 **V8 微任务检查点**把此前 classic 脚本积压的页面 promise 续体一并排空（宿主回调计时归属到模块臂）。「动态导入未命中快速失败」优化前提不成立（resolve 本身 ~10ms 且为微任务归属），无优化可实施；module-timing 读数在多 module 页面应理解为「执行 + 检查点排空」复合值。
- 浏览器侧可优化面收敛：module prelude/transform 35ms + 首动态导入 ~10ms + resolve glue 尾差 ≈ 50ms 量级；其余 ~1.4s 差距在①页面 bundle 本体执行（Chrome 同付，引擎差异面）②代理合成税 ~0.5s（架构级，账本）③渲染帧/网络。下一优先级转向 ③（帧相位：style 40-56ms/帧 × 装载期多帧）与网络相位测量（HTML 抓取 ~250ms 窗口）。

## 追加：loadMs 墙钟分解定谳 + 跨批噪声模型校准（对全Session A/B 结论的元修正）

- **load 语义统一**（timing-probe 墙钟对齐，同宿主 `Date.now()`）：CDP `Page.loadEventFired`（bench loadMs 计时点）与页内 `addEventListener('load')` 是**同一事件**——墙钟差 12ms（cdpLoad t0+3941 / 页内 t0+3953）。bench 指标诚实，无需修正；此前「页内 loadAt 2335ms 更早」是 initSource 时钟起点差异（t0=上下文创建 ~+500ms，非导航零点），非两个 load。
- **权威墙钟时间线**（census + bench 交叉，nav begin 为零点）：0-520ms 文档/CSS/首屏 JS 抓取（**7 个首屏 JS 全部 508-524ms 完成**，h2 并发正常——网络非瓶颈，「网络相位 250ms」结论维持）；580-2190ms 页面 bundle 执行（6 个 >40KB 大臂连续排队：+580/632/953/1088/1122/2186，合计 ~1.6s）；2190-2840ms settle 尾巴（脚本 fetch 回调落定→突变→最后两个重渲染带 +2817/+2876 各 75ms，渲染会话静默后 `ready_for_load_event` 判真）；load 里程碑 +2839。装载后：非关键资源闸（`defer_noncritical_fetches`）到脚本阶段结束才开——67 张图 6.7s 才开始抓、8.6s 完成，不影响 loadMs。
- **loadMs ≈ 抓取 0.5s + bundle 执行 1.6s + settle 尾 0.65s ≈ 2.8s（最快运行）**，bench 中位 3996ms 的额外 ~1.1s 是**跨批运行漂移**（同二进制同协议：census 轮 +2839 vs timing-probe 轮 +3941）；批内 3 样本散布仅 180ms（3857/4037/3996）。
- **元修正（解释全 Session「A/B 无收益」模式）**：跨批对比在 ±1.1s 漂移带内对 <1s 的改动**不可判**——WithAttrs/WithVars/DOM 源惰性化/shim 税②③等轮次各自攻击 30-100ms 切片，跨批 bench_batch 中位数比较必然淹没在漂移里。后续验证纪律：**同批交错 A/B**（同时间窗内 A/B/A/B 交替 ≥4 样本对，只比批内差值），或只接受理论面 >1s 的改动做跨批验证。
- **代理合成税量化修正**：此前「35k×15µs≈0.5s」来自临时 wrap 直测，与 tick census 归属（14/438 样本 ≈ 48ms）矛盾一个量级——wrap 直测改变了内联/优化形态，采样归属更可信：载体税实际 ≈ 50ms 量级。真实 distributed 税 = 953k 陷阱入口 × 每入口 prologue（内部键短路/收养检查/expando 快路/memo 查）≈ 0.1-0.3s，且前几轮快路刀已收走大头；进一步压榨（值面 memo/跳转表化）预期 <0.2s，风险/收益比劣化。
- **剩余差距的正确分解**（loadMs ~2.8s 最快值 vs Chrome 0.6-2.2s，差 ~0.6-2s）：①bundle 执行 1.6s 中页面代码本体 ~1.2s（Chrome 同付，引擎差异 ≈ V8 代码缓存/编译策略，架构级）+ 浏览器侧 slice ~0.2-0.4s（IO shim `_compute` 逐 target gBCR、rectFromSel、陷阱 prologue 残余）；②settle 尾 0.65s（突变→重渲染带→静默判定的架构节奏，可压 ~0.3s 理论面）；③抓取 0.5s 已接近 h2 极限。**无单刀 >0.5s 的安全可实施项**——下一刀需在 IO shim 逐 target gBCR 批量化（IO._compute 16 ticks + rectFromSel 17 ticks ≈ 8% 执行时间）或 settle 判定提前（脚本阶段收尾立即静默检查）中选。

## 追加：干净 V8 tick 采样 + IO rect 批量化落地（loadMs 效应不可判的诚实记录）

- **采样方法定谳**：`ZW_V8_FLAGS="--prof --logfile=..."` 环境钩子（v8_runtime.rs 平台初始化前注入，零代码改动）+ 无注入 bench_cdp 驱动 = 干净函数级归因。**带 probe_pre 的采样被污染**：`:28:24` 20.4% = probe initSource 第 28 行 `var s = rawNow()`（`__profWrapPre` 包装器自身）——插桩探针歪曲 JS profile ~20%，归因必须用无注入驱动。tick 处理器（`target/v8prof-attr.mjs`）：code-creation 区间二分 + tick 栈帧自内向外找首个 JS heap-code 帧（top-pc 78% 落宿主 .text = V8 内建嵌入段，不可区分）。
- **干净归因**（271 ticks，post-3d8bb8e75）：`_io_rectFromSel` 35（12.9%）+ gCS 逐属性查询 `query :23774` 22（8.1%）+ `_zwLayoutRectTrap` 11（4.1%）+ `_zwDocAllElements` 8（3.0%）+ `_zwTrapGetBodyRef` 7（2.6%）+ `__zw_load_module` 5 + fetch wire glue ~6——**rect/gCS wire 读管线 ≈ 17-18% 为最大连贯浏览器侧 slice**；前两刀（IO root rect 预读、gETB 代际外提）已生效（gETB 62→2 ticks）。native top 78% = V8 内建+ntdll 17.3%（syscall/分配churn，无符号不可分）。
- **IO rect 批量化落地**：RectBridge `register_batch`（`__zw_getBoundingClientRect_batch`，`\u{1f}` 分隔同序身份串，逐项调同一 handler-cell）+ js_worker 默认注册（kill-switch `ZW_IO_RECT_BATCH=0`）+ shim `_schedule` 两相循环（一相收集过文档门 target 身份与 `_compute` 内 `sel||handle` 同式，一次往返；二相按预读 rect 计算）+ `_compute` 第三参 + 宿主缺回调逐项回落。正确性：派发微任务无 DOM 变更，同 turn 布局不可变 → 批量与逐项读恒等；entries 序不变。钉测：rect_bridge batch 纯函数测 + IO e2e（批量 mock 几何 + delete-global 回落面）。
- **A/B（同批交错 4 对，本 Session 首次按新纪律）**：ON 中位 3926（3769/3778/3926/4044）vs OFF 中位 3981（3795/3817/3981/4030），Δ=55ms **散布带内不可判**。机理修正：35 ticks 大部分是**装载后** IO 活动（懒加载轮询），load 事件不等它们——本刀的真实价值 = 全程 CPU 削减 + 为后续 IO/懒加载刀铺结构，loadMs 效应 ~0-60ms 本就低于可判阈值。
- **基线 A/B 定谳（HEAD~1 文件交换法）**：engine 全量 4845P/111F 与 renderer 全量 388P/15F 在两代 HEAD **逐一相同**（含 `renderer_js_worker_observer_tick_refires_on_size_change`、gBCR ambiguous_tag 等 suspect 项）——全部既有基线，非本刀引入；旧记录「engine 部分 / js_worker 8 项」的基线计数过时，以本轮 111/15 为准。
- **下一刀候选更新**：gCS 逐属性 wire 查询缓存（`query :23774` 8.1%，元素级 computed style 串按代缓存——动画钟/有效性是正确性面，需设计稿）；settle 判定提前已被 census 否证（load 前末帧 +2817 → load +2839 仅 22ms，尾巴是正当回调+重渲染带工作）。

## 追加：Chrome 本机参照基线实测 + gCS 刀否证（差距结构性重构）

- **Chrome 参照（本机首测，headless=new --disable-gpu 冷 profile，bench_cdp 同协议）**：load = 548/592/648/537/647ms 五样本，中位 **~615ms**，DCL ~410ms，els 1487。objective 假设的「Chrome 0.6-2.2s」实测落在 0.54-0.65s——**真实差距 ~3.3s**，比此前全部归因的假设上界更大。测量脚本沉淀（`target/bench-chrome-one.ps1` 单样本模式；同脚本多实例迭代会因 `$profile` 自动变量遮蔽 + 端口复用打到旧实例——单实例单调用才可靠）。
- **结构性事实**：Chrome DCL 410 → load 647 仅 **240ms** 完成 deferred scripts 执行 + 初始资源收口；我们同段 3.4s（DCL 506 → load 2839-3941）。同是 V8（同版本代际），主 bundle 执行差 **~8 倍**（我们 580-2190ms ≈1.6s vs Chrome ~200ms 级）。此前「bundle 本体执行 Chrome 同付」的定性**被推翻**——Chrome 付的 bundle 执行成本 ~0.2s 不是 1.6s。
- **8 倍差的主嫌疑（下一轮归因方向）**：页面代码在 shim 层做更多/更慢的工作——①宿主 wire 总开销：插桩 run 59,843 次宿主调用 ~590ms（含 wrapper ~20% 虚高，真实 ~470ms），几乎全部落在 load 窗口（stats 只计 load 前）；②事件派发/rAF/IO/resize 等 shim 合成通道的频率与语义差异导致页面框架（Vue scheduler 等）做更多工作（页面函数 B:222 等 340/438 ticks 是「页面代码」但工作量可能是我们环境诱增的）；③457 个 Execute 臂排队过沙箱边界的编排开销。可用 Chrome CDP Profiler domain 测同页 JS 总时间做对照（下一轮大归因）。
- **gCS 逐属性缓存刀否证（不实施）**：插桩 run 宿主调用台账显示装载窗口内 gCS 通道几乎不用——`__zw_get_computed_style_by_handle` 仅 6 次/66.4ms，selector 通道未进 top20；8.1% ticks 为**装载后**轮询流量。按精准原则不实施（复杂度：动画采样通道先于值缓存 M2-S2a、pending 窗口内 `_zwApplyGeneration` 不 bump、CSSOM/adopted/shadow 多失效源）。
- **单次强制布局实测**：`__zw_getBoundingClientRect` 145 次/259.6ms，**单次 max 107ms**（首触全文档强制布局）+ gCS by_handle 单次 max 66ms——布局引擎首刷与强制 style flush 是 load 窗口内最大的单点宿主成本（Chrome 同场景为增量布局，无此单点）。

## 追加：Chrome CDP Profiler 对照——同页 CPU 4-8 倍差坐实（工作量诱增定谳）

- **Chrome 侧剖面**（Profiler.setSamplingInterval 500µs，9s 窗，loadEventFired 505ms）：profiled wall 9014.7ms 中 **(idle) 8530.6ms = 94.6%**——Chrome 加载完 bilibili 后几乎全程睡眠。非 idle 合计 **~484ms**：(program) 119.7 + GC 12.0 + 页面函数 ~350（top：log-reporter `f` 37.1、minntaki-wasm-sdk 匿名 33.3、laputa index 10.9/9.3——单函数自时间无一超过 40ms）。
- **我们同窗**（同协议同 URL）：JS worker 457 臂持续占用（6 大脚本臂 580→2190 连续 1.6s 墙钟）+ 渲染线程 156 次 mutationrender + 7 帧共 ~729ms——总 CPU **~3-4s，为 Chrome 的 4-8 倍**。同一段页面代码、同为 V8，CPU 差 4-8 倍 = **工作量诱增（页面在我们环境做更多次/更慢的同类工作）为主因**，非「页面代码本体不可优化」。
- **诱增构成候选（按证据排序）**：①宿主 wire 总量 59,843 次 ~470-590ms（gBCR 145 次/259.6ms 单项最大——每次触发 pending 布局重算，load 窗口 156 次 mutationrender 互相放大）；②代理陷阱 953k 入口 × prologue ≈ 100-300ms；③异步唤醒面 308 次 ResolveAsyncCallback + promise 续体 drain glue（103 ticks）；④微任务检查点风暴（模块边界 75-95ms）。①④有既存结构，②③是 shim 架构面。
- **下一刀排序**：A) gBCR 强制布局成本（259.6ms/145 次，单次 107ms 单点）——pending 布局重算的增量化为最大单项；B) 原生绑定覆盖审计——js_worker 已装 `install_worker_native_dom_bindings`（R384 default-on）但热路径仍走 `__zw_*` 字符串 wire（__zw_parent 20,492 次、get_attr_handle 7,650 次）——查这些算子为何未走原生通道；C) 定时器/IO 唤醒节流对照 Chrome 语义。每刀独立 A/B。
- 工具沉淀：`target/chrome-profiler.mjs`（Profiler domain 采样 + 自时间聚合 + load 事件标记；注意 .mjs 内不能用 require——JSON 落盘改 import fs）。

## 追加：候选刀 A/B 实施前审计——双双否证（memo 已存在 / 原生通道是未路由脚手架）

- **刀 B（原生绑定覆盖审计）定谳**：R384 装的原生绑定是**已安装未路由的脚手架**——webview（webview.rs:4238）与 worker（js_worker.rs:1566）两路径都只经 escape-hatch 注册 `__zw_native_get_document`/`__zw_native_create_element` 等**工厂全局**，shim 对其零引用（全 shim 仅 part03:2460 一处注释）；页面对象恒为 shim proxy（953k 陷阱入口佐证）。mod.rs:11 明示「run_page_scripts 生产接线…为**下一切片**」——即生产路由从未实施。「恢复原生通道」= 补完整个路由切片（shim proxy 承载 FORM named-first 门/CE 机制/expando/live collections 数千行为面），多周工程非单刀。原生绑定在 dom_bindings 自测（直呼 escape-hatch）可达，生产页面不可达。
- **刀 A（gBCR 增量化）实施前审计**：`RECT_LAYOUT_CACHE` 布局 memo **已存在**（rect_bridge.rs:440-479，键 html+drain_gen+mlen+viewport + `generation_cache_matches` 校验 css/adopted/外链条目代际）；命中校验用 `Arc::ptr_eq` O(1)（computed_style_cache.rs:7094）。145 次 gBCR = 1 次 107ms 冷窗口首算（1MB HTML parse+style+layout，正当成本）+ 144 次 × ~1.8ms 命中（含 ~1MB html 串比较 ~0.1ms/次）。剩余可削减 ~50-150ms（命中路径解析+校验），非此前估的 250ms 单刀。
- **真正的结构肥肉（下一阶段排序）**：①**双布局**——worker 桥 pending 视图（gBCR/gCS 触发）与渲染管线 mutationrender 对同一文档各算一遍布局（156 次 mutationrender × 全管线 vs 桥内 RECT_LAYOUT_CACHE），共享/合并是架构刀；②**原生路由切片**（mod.rs:11 挂账的下一切片）——让页面可见 DOM 走原生对象，绕开 953k 陷阱入口与字符串 wire，预期削减 shim 层大部分诱增 CPU；③两者都是多会话工程，单轮 A/B 验证的微刀已收敛殆尽（各 ~50-150ms 理论面）。
- 结论诚实化：Session 已实施的可单轮完成 knives（陷阱快路/IO 批量/谓词放宽/DOM 惰性化）理论面均在 50-150ms 级且多被散布带吞没；3.3s 差距的主体（bundle 执行 1.6s vs Chrome 0.2s）需要 ②原生路由 或 ③双布局合并 这类多会话结构刀才能撼动。

## 追加：逐操作 DOM 读税实测（25-30x）与测量盲区定谳（RFC Stage 0 依据）

- **机制实验**（dom-bench.mjs，200k 次 4 属性读 className/id/tagName/nodeType，双引擎同脚本各 2 轮）：ZeroWeb **186-200ms** vs Chrome **5-9ms**——**每属性读 ~310ns vs ~15-35ns，25-30x 税**。wire 计数铁证：200k 读触发 **600,000 次 `__zw_get_attr_handle`**（每读 className/id/tagName 各付一次完整 wire 往返；nodeType 本地）。誠實边界：装载窗口台账显示 bilibili 装载期 attr wire 仅 7,650 次/6.4ms——**attr memo 刀对 loadMs 无效**（价值在装载后：953k 陷阱入口的持续税）；但本实验把「原生路由切片」的机制论据从推测升级为实测铁证。
- **测量盲区定谳（RFC Stage 0）**：我们侧 `--prof` 采样器不可靠——270 ticks、间隔中位 15.7ms（p90 62ms）、µs 时间轴、**load 窗口中段（1-3.75s）全空**且零 EXTERNAL 态样本，总时长推算自相矛盾；Chrome CDP Profiler domain 同期 9,065 样本（500µs 间隔）干净可用。我们的 headless CDP **未实现 Profiler domain**（Profiler.stop 返回空）。「bundle 执行 1.6s 中纯页面 JS 占比」因此**当前不可分解**——1.1s「页面 JS」估值混入了 wire/调度/等待。RFC Stage 0 = 实现 renderer CDP Profiler domain（V8 CpuProfiler 桥，~1-2 天）或修复 --prof 采样可靠性，之后才可能把结构刀的 A/B 验证做到签名级。
- **RFC 主案收紧**（原生路由切片的论据重构）：其 loadMs 论据不靠装载窗口 wire（已 memo 化），而靠 ①逐操作 25-30x 税在页面框架代码（Vue 响应式/模板编译产物的属性密集循环）里的放大——需 Stage 0 的可靠采样器定位页面函数级差距；②装载后 953k 陷阱入口的持续 CPU（4-8 倍总 CPU 差的主体）。

## 追加：Stage 0 落地——高分辨率定时器修复 --prof 采样（270→2700 ticks），CPU 差精确化为 5.6x

- **根因**：`--prof` tick 采样器走 OS 定时器，Windows 默认 15.6ms 分辨率 → 实测间隔中位 15.7ms（p90 62ms）且 load 窗中段饿死。**修复**：js_worker bootstrap 增 `ZW_PROF_HIGH_RES_TIMER=1` 门控的 `timeBeginPeriod(1)`（winmm；进程级副作用仅显式测量运行承担）。实测 270 → **2700 ticks**（恰为 15.7ms→1ms 预测比 10x），GC 态样本出现，deeper-JS-frame 未命中仅 9.8%。
- **签名级归因**（probe_pre 插桩 run，`:28:24` 468 ticks=17.3% 为探针包装器，扣除后 ~2232 有效）：**JS 线程忙 ~2.7s（1ms 采样）vs Chrome 同窗 ~0.48s = 精确 5.6x CPU 差**。引擎 shim 胶水面合计 ~30%：`decode :33597` 109 ticks（4.0%）——**已定位 = `TextDecoder.decode()`**（blob 轴线 33597 = part02.js:1805，encoding-compat M2 host 有状态 decoder；bilibili fetch 响应体 2.9MB JS+文档+JSON 全经 shim TextDecoder→host wire 往返解码，潜在刀面：utf-8 快路/wire 直返串化）、`_fcKind` 2.7%、gCS query 2.9%、`_io_rectFromSelBatch` 3.7%（上轮批量刀在剖面可见）、`__zw_load_module` 2.1%、`_zwTrapGetBodyRef` 1.8%、set/write 2%、querySelectorAll 1.2%、`_domRectFromId`/`_childNodeList`/`_r140Refresh`/`_makeResponseFromWire`/`_zwDocAllElements`/`_makeProxy` 各 0.6-0.9%。native top 57%（V8 内建嵌入段）+ ntdll 16.5%（syscall/分配 churn）+ VCRUNTIME 5.6%。
- **RFC 数据基座齐备**：页面函数级差距（我们 vs Chrome 同函数分布）、wire decode 热点（decode/fcKind/makeResponse ~7%）、原生路由/双布局两案的量化前置全部就位。Stage 1 候选排序更新：A) wire payload decode 通道（~110ms，避免 base64/串化或增批）；B) 原生路由切片（多周）；C) 双布局合并（多会话）。

## 追加：Stage 1-A 签名验证通过 + RFC 主案入档（docs/specs/native-dom-routing-rfc.md）

- **签名验证**（重建含远端 web-animations 提交，probe_pre 插桩，2693 ticks）：**`decode` 从 top-20 完全消失**（上轮 109 ticks/4.0% → <0.7%）——ASCII 快路生效。新排序：`_io_rectFromSelBatch` 219 ticks（8.1%，升为最大 shim 项——含宿主 rect 查询挂账）、`get :108653` 4.8%、`_fcKind` 3.0%、gCS query 1.8+1.4%、页面 bundle 函数（`y :222:990` 1.2%）开始进入可见区。JS 线程总时长 ~2.69s 持平（decode 削减被轮次 IO 波动稀释）。
- **RFC 主案**（`docs/specs/native-dom-routing-rfc.md` v0.1 草案）：现状盘点（两个互不相通 DOM 对象世界）、混合分派设计（原生 accessor 已迁移域 + internal-slot 兼容分派未迁移域，单 API 粒度回退）、正确性门 G1-G5（测试全绿/双臂 pin/mutation 契约/身份域/签名级 A/B）、六切片 S-A~S-F（路由开关→Element 读面→树变更→事件 observers→CE+forms→flip），每切片独立审批实施。

## 追加：Stage 1-A 落地——TextDecoder ASCII 快路（文件交换 A/B 三臂定谳）

- **实施**（part02.js `_zwUtf8FastDecode` + decode 非 stream 臂）：仅**全 ASCII** 响应体走快路（批量 `String.fromCharCode.apply` 8192-chunk 直组串），含多字节返 null 回落逐字节状态机（U+FFFD/fatal/long-form 排除语义逐位不变）；stream 面不走快路（跨 chunk 状态驻留不变）。
- **A/B 三臂**（同机同协议文件交换，3MB 合成体）：①纯 ASCII：状态机 114-115ms → 快路 **44-63ms（~2x）**；②mixed 1% 多字节：escape+decodeURIComponent 全串两遍臂 122-149ms **慢于**状态机 115-119ms（首轮实现的该臂被 A/B 否证弃用）→ 回落臂 113-120ms 持平 ✓；③语义 parity 钉测 7 面（ASCII/多字节 BMP+astral/非法 non-fatal U+FFFD/overlong/截断尾/fatal throw/stream 驻留）+ 既有 streaming/legacy labels/R2771 全绿。
- **预期 loadMs 效应**：bilibili 装载窗口 decode 税 109ms 中响应体主体为纯 ASCII JS/JSON → 减半 ≈ **-40~60ms**——签名级（decode tick 份额）可验，loadMs 仍在散布带边缘；后续按 ZW_PROF_HIGH_RES_TIMER=1 + v8prof-attr.mjs 复测 decode 份额（预期 109→~50 ticks）。
## 追加：route ON 生产 flip 定谳——同批交错 A/B 首次可验证 loadMs 收敛 -1.1s（28%），ZW_NATIVE_ROUTE 默认 on（2026-12-25）

- **A/B 实测**（bilibili 同批交错 4 OFF + 4 ON 交替，fresh profile per run，bench_cdp 同协议；第二批 4 对独立复现）：OFF 3788/4094/4271/3892（中位 3993ms）vs ON 2870/2876/2905/2897（中位 2887ms）——**Δ≈-1106ms，远超 ±150ms 散布带**，session 首次超带收敛。
- **机理**：S-C.3 className flip 臂 + S-B.0 accessor attr-fresh consult + §5.3 增量失效 memo 组合——bilibili 框架 className 密集读（百万级/装载）从 trap→wire→Rust（~310ns/读）转原生 accessor+memo（~90ns/读），每读省 ~220ns × 百万级 ≈ 1.1s。此前 §5.2/§5.3 synthetic 否证条件已变：增量 memo 消除写风暴 +31% 劣化、写面（S-C.0/1）+身份桥（S-C.2）补全通道。
- **生产 flip**（652d155c9）：ZW_NATIVE_ROUTE opt-in → kill-switch（=0 回退 shim 全量路径）。flip 后 bench_batch 6 有效样本 loadMs 2830-2924ms（中位 ~2887ms），对比 flip 前基线 3995ms（6 样本中位）——**基线由 ~3995ms → ~2887ms（-27.7%）**。native_route 钉测 6/6 全绿；全量失败集 102F vs 114F 前值（远端修复缩减，零新回归）。
- **诚实边界**：收益限于 className 读路径；id 读仍走 wire、text 域/getComputedStyle 未接入——下一目标按剩余窗口签名级采样重排热点后择路。
## 追加：route ON 默认 flip 回退——Range 变异 × 未 drain 快照换代查询 miss（2026-12-25）

- **回归暴露**：flip 默认 on（652d155c9）后 renderer_js_worker_range_mutation_ops_r2929 失败（16F vs 15F 漂移基线；kill-switch OFF 复跑 15F 逐项一致定位为 flip 引入）。
- **复现面**：Route ON 加载 → Range deleteContents/extractContents/insertNode 变异 → apply_mutations_to_html + set_dom_snapshot（无 context rebuild、无 mutation drain）→ `getElementById`/`querySelector` 对变异元素（#dc/#ic）返 null，未变异元素（#cc）正常。
- **排除面（证据）**：native 世界健康（`__zwNativeElFor('#dc').tagName/getAttribute('id')` = DIV/dc ✓；native `query_selector_all('*')` 全 id 正确）；wire 健康（`__zw_get_attr('#dc','id')` = "dc" 双模式 ✓）；getElementById 期间 flip arm 零触发（__zwNativeElFor/__zw_native_query_selector hook 零流量）；快照 html1 与 recorded mutations 双模式逐字节一致。
- **观测特征**：getElementById 匹配走 `queryOne('[id="…"]')`（part03:47354 形）——ON 下 `__zw_get_attr_lw('#dc','id')` 一次调用返 "dc" 但最终 null（OFF 两次调用命中）；shim 元素 `getAttribute('id')` 经 flip arm 对 #dc/#ic 返 null（attrIdPerEl=" cc,ec,null,null" vs OFF " cc,ec,dc,ic,"）。分歧在 shim 查询/attr 表层与 route ON 装载的交互，机制未闭合。
- **实验陷阱**：首脚本前挂 hook 被 context 生命周期清空（`__flipLog`=undefined；T9 首文档快照免等待 + bootstrap 异步窗），实验需锚点在快照 apply 稳定后。
- **决策**：按「行为回归不带病交付」回退默认关（opt-in 复原）。flip 面（S-C.3 className 臂 + S-A.2' getAttribute 臂）保留，`ZW_NATIVE_ROUTE=1` 可复测。重 land 前置：闭合 shim 查询层与 route 装载的交互根因（怀疑 queryBody/attr 表 cache 在 route ON 装载期的失效时序；或 pending world 未 drain 队列与 flip 臂的元素记账冲突）。
- **生产影响评估**：回归流程（未 drain 手工 apply + 同 context 快照换代）是测试形态；生产 renderer 每 batch drain + 逐帧 publish。bilibili 真页 A/B 6 样本 route ON 无功能性破坏迹象（渲染/674 elements/pinia 有效）——但真页粗粒度校验不能证明无隐性查询 miss，重 land 需先闭合根因。
## 追加：r2929 根因闭合 + 修复落地 + route ON A/B 复测否定（2026-12-25）

- **根因链闭合**（门级插桩 part06 getElementById + part05 s81 + part03 flip arm）：gEBI 主查 `__zw_query_match('[id="dc"]')` host 命中（M=true）→ s81 门 `_zwIdConViolated`：`_zwIdCurOfSel` lw 原始读 = "dc"（host 真值正常），但 k257 交叉核对取 **proxy getAttribute('id')（经 S-A.2' flip arm → native accessor）= null** → k257 以 proxy 读覆写 cur=null → `null !== 'dc'` violated → base 命中误杀。native accessor 此刻返 null 的机制：快照换代（SetDomSnapshot → defer_dom_source_refresh 惰性）+ 未 drain pending 队列窗内，native id 读（快照语义）与 shim 补偿链权威（k257 设计假设 proxy 读=页面可见真值=shim latest-wins）打架——flip arm 让 proxy 读变成 native 快照读，超出了 RFC §5.1 B-0「id/name 身份属性由 shim 补偿链权威」边界。
- **修复**（flip arm wrapper，part03）：身份属性（id/name）不路由 native——wrapper 内回落 wire 直读（与 .id 属性臂同链：handle → `__zw_get_attr_handle`，sel → `__zw_get_attr_lw`）；其余属性照走 native。route OFF 时 flip 条件假零影响（结构保证）。className 臂不动（k257 只交叉核对 id）。
- **验证**：r2929 route ON 通过；renderer 双态（ON/OFF）各 15F 与漂移基线逐项一致（零新回归）；engine native_route 钉测 6/6；engine 全量 106F（animation 系 8F 双态完全一致=远端 web-animations 提交漂移，与本刀无关）。
- **A/B 复测否定**：修复后两批交错 A/B（4+4 对，fresh profile）**-1.1s 不可复现**——批1 OFF 中位 4500ms / ON 4430ms（-70ms），批2 OFF 4048ms / ON 4177ms（+129ms），ON 无优势。**§6.5 首轮 -1106ms 判定为单窗环境伪效应**（上轮 ON 样本异常集中 ±17ms + 两态窗位相关；交错设计不能对抗整窗同步漂移）。教训：单窗 A/B 的「远超散布带」结论必须跨窗复测才能采信。
- **定谳**：route ON 保持 opt-in（=1），flip 面功能可用（r2929 已修）；默认 on 的重 land 无 A/B 论据支撑。className flip 每读 ~220ns 的微观节省在真页 loadMs 不可见——读税份额低于散布带，与 §5.2/§5.3 synthetic 否证结论一致（生产真页 A/B 亦然）。
## 追加：route OFF 生产态签名级分解——native 构成符号化定谳（2026-12-25）

- **采样**（route OFF 生产默认态，ZW_PROF_HIGH_RES_TIMER=1 + --prof，bilibili 11s 窗协议同 bench_cdp）：3168 ticks（vm_state s0=3164）。**top-of-stack：zero-renderer native 53.9% + ntdll 16.8% + VCRUNTIME 6.1% = 76.8% native**；JS 面碎片化无单一主导。
- **JS 函数 top**：`_io_rectFromSelBatch` 11.1%（IO rect 批量 host 函数）+ `query` 9.1%（选择器引擎）+ `_zwLayoutRectTrap`/`_domRectFromId`/`IntersectionObserver._compute` 合计布局读域 **~16.7%**——getBoundingClientRect/IO 懒加载域是 shim 后第二大 JS 成本。
- **native 构成符号化**（DbgHelp 就近匹配，top-30 RVA≈200 ticks 代表性样本）：**V8 执行+GC ≈55%**（Builtins StrictEqual/KeyedLoadIC + **Scavenger/Marking/StringTable/WeakMap Ephemeron**——shim WeakMap 缓存（_zwFormCollCache/_zwChildrenCollCache 等）的 Ephemeron 表扫描是系统性 GC 压力源）；**zero_dom Document 方法 ≈22%**（create_document_fragment/attr 比对/popover/xml 检测）；**html5ever tokenizer + BufferQueue ≈12%**（settle 期动态注入逐次 parse 仍在付解析税）；样式 matcher/taffy grid ≈6%。
- **OFF vs ON tick 对照**：同窗同协议 OFF JS 忙 3168 ticks vs ON 1174 ticks（**2.7×**）——className flip 真实大幅降低 JS 忙，但 loadMs A/B 无差异（两批 8 对）→ **收益落在 settle/后台忙窗，不在 load 关键路径**。修正上轮定性：-1.1s 是环境伪效应，但 ON 的 JS 忙削减是真实的（对交互期 CPU/功耗有意义，对 loadMs 无）。
- **剩余 ~3.3s 差距构成定谳**（route OFF）：①页面 bundle 执行 + V8 GC 压力（native 55% 主体 + JS 混淆函数）——shim 对象模型的 WeakMap 密集缓存放大 GC；②DOM 操作域（io_rect/布局读/query，JS ~26% + zero_dom 22%）——布局依赖读走 wire→Rust 布局管线；③html5ever 解析税 12%（动态注入逐次 parse）。三块均无单轮可验证 loadMs 刀：GC 削减（WeakMap→代际 Map）与解析器复用为新增结构性候选（量化前置已就位），维持「剩余收敛需结构性工程」结论。
## 追加：prof log 段级时间分解——load 关键路径段定位（2026-12-25）

- **方法**：tick 行时间戳（µs）均匀 8 段归因（offprof1，isolate epoch 47ms-16.2s）。段边界显示为 ms。
- **段形状**：seg0 [47-2068ms] 146 ticks/96% rust（renderer bootstrap + shim 装载，轻忙 7%）→ seg1 [2068-4088ms] **仅 5 ticks（连接/网络空窗 ~2s）** → seg2 [4088-6108ms] 274 ticks/81% native（导航开始 + 网络 + HTML parse）→ **seg3 [6108-8128ms] 838 ticks 峰值 + seg4 [8128-10149ms] 873 ticks 峰值（bundle 执行主段，43% 忙度：页面 JS baseline IC 密集 + rust wire 处理）** → seg5 [10149-12169ms] 336 ticks（`_zwDecodeBytesPrefix`/`_zw_utf8_decode_state` settle 资源 decode）→ seg6/7 递减 settle 尾。
- **load 关键路径钉段**：load 事件 ≈ 导航（seg2 起点 ~4100ms epoch）+ ~4000ms ≈ seg3/4 边界——**bundle 执行段（seg3+seg4，1711 ticks）确认为 load 窗主体**，构成 = 页面 JS 执行（IC 密集 baseline）+ rust wire 处理。bootstrap 段（seg0）轻忙非大头；网络空窗 seg1 ~2s 与既有「网络 0.5s + 连接 setup」一致（renderer isolate 先于导航创建）。
- **决策含义**：三块结构性构成中，**bundle 执行（页面 JS + GC + wire）主导 load 窗**；io_rect/query 域（settle 窗更重）不在 load 关键路径前列——结构性投资优先级应为 ①bundle/GC 域 ②解析器 ③布局读域（settle/交互收益为主）。段级证据入档供路径定夺。
## 追加：JHD P2 收口——bilibili 真页影子等价抽样 PASS（2026-12-25）

- **抽样**（真页 ZW_JHD=1 影子并存形态，bench_cdp 11s 协议 + CDP evaluate 三面对比）：**elements JHD 2262 = shim 2262（0% 差）**；id 身份抽样 **14/14 全命中**（shim `[id]` 枚举前 30 → JHD getElementById 对位）；title 文本匹配 ✓（25/25 字符）。loadMs 4237（影子并存零行为影响确认——页面完整渲染，snapshots elements=2260 与影子计数同源量级）。
- **域状态**：D0 内核/D1 树写（双树物化）/D2 attributes/D3 查询（本地走查）/D4 text+HTML（双 parse 物化）五域落地，钉测 8/8；dom-bench 直字段读 0.6ms（RFC §8 <20ms 标尺达成，~300x 收敛）。
- **P3 前瞻**：events/CE/MO 域（D5-D7）——页面事件派发面是 flip 前最大缺口；ZW_JHD 视角 flip 评估仍需 D5+ 域覆盖与多窗 A/B（RFC §6.1 P5）。
## 追加：JHD 影子等价抽样扩展到 classList/style/事件面——六面全 PASS（flip 评估前置达成）（2026-12-25）

- **扩展抽样**（真页 ZW_JHD=1 影子并存 + 影子对象上 round-trip 操作——页面无感）：基础三面（elements 1657=1657/0% 差、id 11/11、title ✓）+ **classList round-trip PASS**（add/contains/remove/className 反射/还原）+ **style face PASS**（setProperty/getPropertyValue/attr 串反射/removeProperty）+ **事件面 PASS**（两相序 body-cap→target 合并→body-bub + this/target 语义）。
- **行为面缺口清单（flip 评估输入）首项实锤即修**：`firstElementChild`/`lastElementChild` getter 缺失（影子抽样 no-el 暴露）——D1 面补齐。事件面判据修正一处：target 阶段 capture listener 合并触发为 spec 正确行为（初版误标 wrong）。
- **flip 评估状态**：六面等价 PASS 后，D0-D8+D7CE 域覆盖的 JHD kernel 在真页影子形态下功能等价确认。flip 前剩余缺口：D9 接口表（具体接口 instanceof）/forms/tables 长尾域——flip 试点风险评估的输入（RFC §6.1 P5）。
## 追加：JHD flip 评估窗 1——功能可行确认 + loadMs 无即时收敛（多窗 1/3）（2026-12-25）

- **形态澄清**：P1 影子接线的 `__jhdBootstrap` 已含 `globalThis.document = doc` 覆盖——**ZW_JHD=1 影子模式即 flip 事实形态**（页面 document = JhdDocument；shim 的 window 面基底保留）。上轮真页跑（elements 2260 完整渲染）即 flip 形态实证。
- **窗 1 A/B**（同批交错 4 SHIM + 4 JHD，fresh profile）：SHIM 中位 **4060ms**（3880-4159）vs JHD 中位 **4123ms**（4102-4178）——Δ **+63ms**（JHD 略慢，散布带内）。
- **判定**：①JHD document flip **功能可行**（bilibili 完整加载、bench 校验门过——97 missing 清零后的行为面足够页面主流程）；②loadMs **无即时收敛**——DOM 读税（0.6ms/200k vs 186ms wire）的微观收益在真页 load 窗的实际份额远低于 RFC §8 预估（-1.5s 量级预期**未兑现**）；③JHD 略慢的可能成分：精简行为面在某些页面路径的 fallback/额外走查——需 P3 后续域（D5 事件源/D9 长尾）补齐后复测。
- **多窗纪律**：窗 1/3 完成；窗 2/3 需不同时段复测（跨批漂移带 ±1.1s 教训）。三窗收敛结论一致后才可定谳 flip 的 loadMs 效应。**诚实边界：RFC §8 的 -1.5s 量级预期在窗 1 被否定**——load 窗构成（bundle 执行/网络/渲染）主导，DOM 读操作非关键路径主体（与段级分解 seg3+4 结论一致）。
- **战略含义**：JHD 路线的价值重定位——**架构收敛性验证已完成**（JS 堆 DOM 可行、等价、可维护），loadMs 收敛需要交互期/读密集场景红利（IO observer/框架轮询/SPA 路由切换——settle 窗与运行时），或配合渲染管线（阶段 3）的网络/解析深化。flip 生产决策建议**缓行**（无 loadMs 收敛论据 + 行为面长尾风险）。
## 追加：JHD flip 三窗定谳——无 loadMs 收敛，flip 生产决策缓行（2026-12-25）

- **三窗数据**（多窗纪律 ≥3 时段完成；同批交错 4+4，fresh profile）：窗1 SHIM 4060/JHD 4123（Δ+63）→ 窗2 SHIM 4118/JHD 4162（Δ+44）→ 窗3 SHIM 4041/JHD 4134（Δ+93）。**三窗一致：JHD document flip 无 loadMs 收敛（一致略慢 +44~93ms，散布带内偏负）**。RFC §8 的 -1.5s 量级预期三窗全否。
- **机理归因**：DOM 读税微观收益（0.6ms/200k，~300x）是真实的，但 bilibili load 窗的 DOM 读操作份额极小（段级分解：bundle 执行/网络/渲染主导——DOM 读非关键路径主体）。JHD 略慢的成分：精简行为面在部分页面路径的额外走查/降级链（比 legacy 的多级缓存链少优化层）。
- **生产决策（定谳）**：**flip 缓行**——JHD 保留 opt-in 架构基座（`ZW_JHD=1`），不作为生产默认。理由：无 loadMs 收敛论据 + 行为面长尾风险（D9 长尾域/布局读 stub）。
- **JHD 价值重定位（最终）**：架构收敛性验证 ✓（JS 堆 DOM 可行/等价/可维护——六面等价+钉测 15/15）；微观性能 ✓（读密集场景 300x）；**load 窗收敛 ✗**（三窗定谳）。红利兑现场景 = 交互期/读密集应用（IO observer/框架轮询/SPA 路由）——值得单独验证（窗内交互指标），不属 loadMs 目标。
- **loadMs 收敛路径剩余（定谳后）**：段级分解的主导块 = bundle 执行（页面 JS+GC）+ 网络 + 渲染帧。对应深化方向：①渲染/网络管线（阶段 3——GPU 管线/连接复用）②交互期指标（INP/帧率）另立目标 ③接受当前水平。**DOM 层架构改造（JHD）对 load 窗无进一步红利**——loadMs 收敛的本体在 bundle 与管线，不在 DOM 读面。
## 追加：B 归因定谳——引擎税否定/GC 否定/Rust 管线 70%（窗 1 之谜闭合）（2026-12-25）

- **纯计算基准**（node V8 vs renderer V8 同脚本无 DOM——引擎执行税隔离）：JSON parse 2.8/2.4ms、sort 8/9ms、str 5/3ms、regex 2/1ms、obj 3/1ms、fib 5/10ms（单样本波动）——**引擎执行税不存在**（0.3-2x 同量级）。「我们 V8 执行慢」假设否定。
- **GC 份额**（gc-share.mjs code 归属，3168 ticks）：GC family 仅 **17 ticks（0.5%）**（Weak/Ephemeron 16 + StringTable 1）——GC 压力假设否定（此前 native-top 代表性样本 ~25% 为偏差；全量 code 归属占比极小）。
- **修正归因**：code 归属 717 ticks（V8 exec 22.1%）+ **shared-lib 2451 ticks（77.4%）**——其中 zero-renderer rust ≈70%（wire 序列化处理/html5ever 解析 12%/布局/渲染）、ntdll 16.8%、vcruntime 6.1%。**load 窗主体 = Rust 管线成本**。
- **窗 1 之谜闭合**：JHD flip 消灭的是 JS 侧 trap→wire 调用开销（V8 exec 22% 内的一部分），但 **Rust 侧 wire 处理/布局/渲染照旧**（写路径序列化保留、快照管线不变）——rust 70% 是 load 窗主体 → flip 无收敛的机理定谳。
- **loadMs 收敛的量化靶点更新**（按份额排序）：①rust wire 序列化处理（批量组包/二进制协议替代逐条字符串）②html5ever 逐次 parse（12%——增量解析/复用）③布局/渲染管线（taffy/CPU 软渲——阶段 3 主体）④网络空窗（seg1 ~2s 连接建立）。**全部为管线级工程（阶段 3 范畴）——DOM 层已无红利（三窗定谳）**。拍板输入就绪：任一靶点均为周-月级管线工程。
## 追加：A 靶点①量化前置——wire 全量普查 304,511 次 + 攻击面清单（2026-12-25）

- **全量普查**（生产 shim 形态，bilibili 11s 装载窗，276 回调全拦截）：总调用 **304,511 次**（此前 attr-only census 73.5k 为子集）。
- **按调用数 top**：`__zw_parent` **71,325（23.4%）**/`__zw_get_attr_handle`+`__zw_get_attr_lw` 合计 ~58k/`__zw_get_ns` **24,914**/`__zw_has_attr_handle`+`_lw` ~27.6k/`__zw_get_style_lw_handle` 15,174/`__zw_parse_url` **15,115**/`__zw_set_attr_handle` 10,051/`__zw_set_style_handle` 7,735/`__zw_contains` 7,732/`__zw_adopt_*` ~11k。
- **按序列化字节 top**：`__zw_canvas_op` **4.08MB**（canvas 帧序列化——字节大户）/`__zw_parse_url` 2.69MB/`__zw_parent` 1.92MB/`__zw_set_attr_handle` 1.58MB/`__zw_get_attr_lw` 1.32MB。
- **GC 份额修正**：gc-share.mjs 全量 code 归属 GC 仅 **0.5%**（17/3168 ticks）——此前 native-top 代表性样本的 ~25% GC 印象为偏差，GC 假设正式否定。
- **攻击面清单（靶点① wire 减负，按性价比排序）**：①`__zw_parent`/`__zw_get_ns`/`__zw_has_attr` 纯读类（~12 万次）——legacy shim 每次走 wire，**JHD flip 下 D1/D9 本地字段已全部覆盖**（flip 的既有红利面）；②`__zw_parse_url` 15k 次（shim URL face 无缓存——**本地缓存/解析 JS 化候选，legacy 形态亦可做**）；③`__zw_canvas_op` 4MB 序列化（批量组包/二进制候选——canvas 动画帧面）；④`__zw_adopt_*` 1.1 万（adopt 面语义审查）。
- **注**：纯读类（①）的 rust 侧处理成本需单独量化（每次 ~2-5µs 推算 12 万次 ≈ 0.3-0.6s——量级与 rust 70% 的 wire 处理部分吻合，flip 已覆盖）；②③④为 legacy 形态可直接优化的新增面（无需 flip）。
## 追加：靶点②判读定谳——parse_url 缓存回退（同批判别法）（2026-12-25）

- **回退提交**：`54f90bbdb`（revert 1452f6a10）。**同批判别**（当前时段 n=4+4，含两次 release 重建）：NO-CACHE 中位 4648ms vs CACHE 4782ms——**Δ+134ms 无正向收益略负**；两组同慢 ~500ms vs 三窗基线 = 时段环境漂移（对两态对称，判别有效）。
- **机理**：rust 侧 LRU 键构造（两次 String clone）+ Mutex 锁 + 命中 JSON clone 的成本 ≈ 或 > url crate 解析本身（解析极快）——缓存开销反超。
- **方法论沉淀（可复用）**：**同批还原对照法**——优化面无法同批交错时（二进制级变更），临时还原 → 同时段对照跑 → 恢复。环境漂移对两态对称，判别有效；比跨批对照（±1.1s 漂移带）判别力强一个量级。m3s1 等 3 失败判别亦用此法（callbacks.rs 还原对照——与缓存无关实证）。
- **靶点清单更新**：②关闭（回退）；③canvas_op 4MB 批量组包为下一候选（字节大户）；①纯读类维持 JHD flip 已覆盖结论。
## 追加：A 路线（wire 减负）评估收口——无可低成本削减冗余，收敛本体确认在管线层（2026-12-25）

- **攻击面③ canvas_op 评估（降级）**：4.08MB 序列化字节的大头为 `decodeImageBitmap`/`toDataURL` 的**图片字节 base64 传输**（必要数据负载，非冗余）；减负需回调协议升级（String args → 二进制通道）——工程大、收益=base64 膨胀消除（×1.33→×1.0），性价比不足，降级。
- **A 路线（wire 减负）最终判定**：①纯读类（12 万次）——JHD flip 已覆盖（本地字段）；②parse_url 缓存——同批判别回退（无收益略负）；③canvas_op——必要负载（降级）。**wire 面无可低成本削减的冗余**——三窗定谳（rust 管线成本为必要处理成本）得到攻击面普查的独立印证。
- **loadMs 收敛的最终路径判定（session 级定谳）**：差距 ~3.3s 的本体 = ①页面 bundle 执行（3MB JS——段级分解 1.6s）②网络（抓取 0.5s+连接空窗 ~2s）③Rust 管线必要成本（html5ever 12%/布局/渲染）。DOM 层与 wire 层均已系统性排除（JHD 三窗 + wire 普查）。**剩余收敛 = 管线级工程（阶段 3：渲染/网络）或产品级接受**——均为用户级决策，非单轮可推进项。
- **Session 遗产清单（可复用资产）**：测量基建（prof 段级/gc-share/pipeline-share/wire-census/同批还原对照法）、JHD 架构基座（D0-D8+CE/MO，opt-in 可演进）、钉测 15 枚、wire census 攻击面清单、三窗 A/B 纪律模板。
## 追加：flip 分离后真形态 A/B 窗 2——真 JHD document 劣化 +457ms（远超散布带，初判负收益）（2026-12-25）

- **形态澄清（关键）**：旧三窗「JHD 组」实测为 shim document + JHD 影子开销的**混合形态**（分离前 ZW_JHD=1 时 kernel 先设 document→shim 后装覆盖→页面实际用 shim document 概率高）——**旧三窗数据作废**。分离修复（f3f3c826d）后 `ZW_JHD=1+ZW_JHD_FLIP=1` 才是真 flip 形态（页面 document = JhdDocument）。
- **分离后窗 2 A/B**（同批交错 4 SHIM + 4 FLIP）：SHIM 中位 **4798ms**（4750-4833）vs FLIP 中位 **5255ms**（4782-5506，8456 离群剔除后）——**Δ+457ms 显著劣化**（远超 ±150ms 散布带）。当前时段整体较三窗基线慢 ~500ms（环境漂移，SHIM 组同步印证——判别有效）。
- **劣化机理**：真 JHD document 下 bilibili 页面运行于精简行为面——布局读 stub（gBCR 零矩形）触发页面懒加载/布局观察的 fallback 链、D9 长尾 API 缺口的异常开销、行为差异降级链——**JHD 精简面在真实重页上的运行成本超过 wire 消除的节省**（wire 消除省 JS 调用开销 ~几十 ms，行为面缺口成本 ~500ms 量级）。
- **flip 效应定谳修订**：真 flip 形态**负收益 -457ms**（初判，窗 3 复测待不同时段）。flip 生产决策从「缓行」升级为「否定（有定量负收益）」。
- **JHD 价值最终重定位（二次修正）**：JHD 微观红利（300x）仅存在于**纯读密集微场景**；真实重页（bilibili 2260 元素+框架）上行为面缺口的运行成本反超。**JHD 作为生产 DOM 的路线在 bilibili 场景定谳为不经济**——保留 opt-in 架构基座（轻页/嵌入式场景资产）。
- **loadMs 收敛结论维持**：B 归因（rust 管线 70%）+ 本轮（真 flip 负收益）——收敛路径确认 = 阶段 3 管线深化（渲染/网络）或接受现状。用户级决策仍开放。
## 追加：管线归因精度边界 + 四靶点对照表定稿（拍板决策包）（2026-12-25）

- **归因链结果**（top-200 RVA 符号化，覆盖 1029/2945 native ticks=35%）：wire/bridge（js_dom_bridge 序列化处理）**仅 6 ticks/0.2%**；zero_dom 4.7%；v8 执行 3.4%+Runtime 3.2%+GC 0.8%（GC 否定复确认）；html5ever 0.6%；style 0.8%；paint/layout 各 <0.5%；alloc 0.3%；**(v8/未知) 20.3%**（DbgHelp 就近匹配误差的 rust 符号）；**剩余 65% native ticks 在 top-200 外的长尾 PC**（未识别 rust 长尾——非 wire/非解析/非布局的散布 rust 工作，可能含 StreamSession 流处理/字符串处理/序列化散布）。
- **靶点判定修正**：①wire 批量组包——**正式关闭**（序列化直击 0.2%，收益上限 <10ms 级；parse_url 缓存同批回退已证同型）；②html5ever 增量解析——直击 0.6% 但 top-1/top-2 单函数为 `HtmlStreamSession::close`（17+12 ticks，流会话收尾面）——**增量/复用候选保留但收益上限 <50ms 级**；③布局/渲染深化——tick 面仅 1.4%（**渲染在独立线程，V8 tick 采不到**——CPU 渲染 730ms 的成本在线程外，此归因法盲区，需进程级 CPU 采样定谳）；④网络空窗——线程外同盲区（seg1 ~2s 连接空窗为非线程证据）。
- **归因精度边界（诚实声明）**：V8 tick profiler 仅采 isolate 线程——**渲染线程/网络线程的管线成本对此法不可见**（段级分解的 seg1 空窗/渲染帧 730ms 即此类）。rust 内部精确定谳需 PDB 级全量符号化（超单轮）。
- **四靶点对照表（拍板决策包）**：

| 靶点 | 已知份额（V8 线程内） | 可削减比例 | 工程量 | 判定 |
|---|---|---|---|---|
| ①wire 批量组包 | 0.2%（序列化直击） | <10ms 级 | 周 | **关闭** |
| ②html5ever 增量解析 | 0.6%+StreamSession 面 | <50ms 级 | 周 | 保留（低优先） |
| ③布局/渲染管线 | V8 线程内 1.4%+**线程外渲染帧 730ms** | 未知（需线程外采样） | 月 | **待拍板** |
| ④网络空窗/连接 | 线程外（seg1 ~2s 空窗） | 未知（需连接级计时） | 周-月 | **待拍板** |

- **拍板请求（最终）**：③④的线程外成本（渲染帧 730ms+连接空窗 ~2s=段级分解最大两块）需阶段 3 管线工程定谳与收敛——**月级投入决策**。拍板前无自主可推进的收敛项（V8 线程内份额已系统性排尽）。
## 追加：flip 形态 IPC 帧反序列化崩溃 bug——renderer 断连根因定位（2026-12-25）

- **崩溃证据**（threads4 跑，browser 主进程 stderr）：`[zero-protocol/ipc] frame deserialize failed: Deserialization error: tag for enum is not valid, found 2; len=330192` → `[zero-protocol/renderer-1] ipc reader terminated`——330KB IPC 帧反序列化失败（enum tag=2 无效）→ renderer 与主进程断连。
- **现象闭环**：窗 2 FLIP 组的 load 后快照 elements=undefined、settle 窗 renderer 进程消失（thread 快照 3 起无 renderer）、FLIP 劣化 +457ms（断连后页面僵尸态运行）——全部由此 IPC 断连解释。
- **帧来源推断**：330KB 帧（JHD flip 形态、bilibili canvas 动画页）——候选：①canvas op 响应帧（toDataURL/decodeImageBitmap 图片数据 ~330KB 量级吻合）②mutation 批次帧。`DomMutation`（engine）**无 serde derive**（renderer 进程内 Arc 共享不经 IPC）——mutation 帧假设弱化；canvas/图片数据帧假设强化（tag=2 = protocol 侧 enum 序 2 无效——需查 zero-protocol 帧枚举对齐）。
- **修复方向（下一轮 P0）**：zero-protocol 帧枚举与发送侧序列化对齐（found 2 = 接收端枚举无此变体——**发送/接收两侧 enum 定义漂移**）；复现形态 = ZW_JHD=1+ZW_JHD_FLIP=1 + bilibili（canvas 页）。普通形态（SHIM/影子）无此崩溃（三窗等正常跑）——**flip 专属协议 bug**。
- **窗 2 数据修订**：FLIP 劣化 +457ms 的主成分 = 断连后页面僵尸态（非 JHD 行为面固有成本）——**JHD 行为面成本的真实量级需在 IPC bug 修复后重测**（当前 -457ms 判定降级为「含断连异常混合态」）。
## 追加：IPC 崩溃协议定位——bincode 枚举反序列化失败（渲染帧快照内联）+ flip 触发路径（2026-12-25）

- **错误源定位**：`tag for enum is not valid, found 2` = **bincode 枚举反序列化错误**（protocol 基于 bincode 1.x；`IpcMessageKind`/paint snapshot 族枚举）。`frame_shm.rs` 注：**Linux 默认 frame_shm 旁路避免 PipeTransport bincode 内联巨大 rgba Vec——Windows 无旁路**（rgba Vec 内联进 bincode 帧）→ **330KB ≈ 渲染帧快照 RGBA 内联帧**（视口子区域/压缩后量级）。
- **tag=2 语义**：接收端枚举变体缺失/漂移——发送侧（renderer）产生了 tag=2 的新变体帧，接收侧（browser）枚举无对应。**flip 专属**：SHIM/影子形态三窗无此崩溃——JHD 影子/flip 树触发的新 paint/compositor 帧路径产生该变体（如 JHD 无布局支撑的 fallback paint 帧）。
- **修复方向**：paint_snapshot/compositor 协议链深挖（renderer→browser 帧枚举两侧对齐；frame_shm Windows 旁路引入为大修候选）——**协议链跨 renderer compositor/browser，需独立轮次**。
- **JHD 路线影响**：flip 形态（ZW_JHD_FLIP=1）在 canvas/动画重页触发此崩溃——flip 生产化阻塞于此协议 bug；影子形态（ZW_JHD=1 不设 FLIP）**不受影响**（等价抽样六面 PASS 的跑为影子形态）。
## 追加：IPC 崩溃二级判别定谳——与 JHD/wire 工作全部无关，远端提交潮引入的生产级协议 bug（2026-12-25）

- **二级判别**（kernel 装载跳过：ZW_JHD=1 但 kernel_script 不执行、纯 shim 形态）：**IPC 崩溃仍发生**（tag=2 invalid，len=335394）——一级判别（影子重建跳过仍崩）+ 二级判别（kernel 装载跳过仍崩）双重实证：**崩溃与 JHD kernel/影子树/flip 全部无关**。
- **bug 性质修订**：**远端提交潮引入的生产级协议 bug**（SHIM 默认形态也崩——非 flip 专属）。时间耦合：崩溃首次见于 threads4 跑（远端 12 提交潮 rebase 后）——嫌疑提交域：orientation-event（da2174317）/shape-detection（eba0bc4b9）/payment-handler（88788705d）/docwfr iframe（2ebffef5c）/webmcp（ca5f32e64）等新 IPC 帧变体——发送侧写入了接收端枚举（bincode `IpcMessageKind` 或嵌套两变体枚举）无对应 tag=2 的变体。
- **影响面（升级）**：SHIM 默认形态生产路径也崩（bilibili canvas 动画页）——生产级 P0。现象链：330KB 帧（渲染帧快照 RGBA 内联/canvas 数据）反序列化失败 → renderer 断连 → 页面僵尸 + load 后快照死。
- **前序判读修订**：窗 2 FLIP「-457ms 劣化」判定作废（断连僵尸态混入两态——数据污染）；JHD flip「负收益」结论撤回待修后重测；**JHD 路线的三窗数据（分离前混合形态）同样污染**——JHD 效应待 bug 修复后全量重测。
- **修复归属**：协议帧 bug 为远端协作线的 P0——建议由引入提交的会话修复（协作者活跃）；我方可协助定位（tag=2 变体对照表可提供）。
## 追加：线程级 CPU 差分定谳——load 窗 renderer 7.7s 双线程超订 + 协作线移交包（2026-12-25）

- **线程差分**（threads-samples.jsonl，4s 快拍；renderer 在 snap3 后因 IPC 崩溃消失，崩溃前窗为有效数据）：**load 主窗（snap1→2，~4s 墙钟）renderer CPU +7687ms（双线程超订 ~2x）**——tid 21528（主执行线程：V8/JS+wire）+3469ms、tid 17668（第二线程：解析/布局 worker）+921ms，其余碎片 <150ms；browser 侧全程 +109ms（轻）。bootstrap 窗 +1922ms（shim 装载/解析 21528+672/17668+422）。
- **构成定谳（合并前序排除）**：load 窗 7.7s = tid21528 主执行（页面 JS bundle+wire JS 侧——纯计算基准已证引擎无税，即为**页面 bundle 自身执行+JS 侧 DOM glue**）+ tid17668 第二线程 ~0.9s（html5ever 解析 12%/布局承载——具体角色需线程内采样定谳）+ GC 0.5% + wire rust 0.2%。**rust 管线 70% 的线程级修正**：tick 归属的 rust 70% 含 V8 内嵌 rust 面与 isolate 线程上执行的 rust 函数——线程级看 renderer 确实双线程超订，但**第二线程仅 0.9s**——管线大头的精确落位需 tid 内采样（挂阶段 3 前置）。
- **协作线移交包（IPC P0 bug）**：症状（tag=2 invalid，330-478KB 帧，renderer ipc reader terminated→页面僵尸+load 后快照死）；触发（bilibili canvas 动画页，SHIM 默认形态也崩——生产 P0）；证据（browser stderr hex dump 256B：浮点 RGBA 模式帧）；嫌疑提交域（orientation-event da2174317/shape-detection eba0bc4b9/payment-handler 88788705d/docwfr 2ebffef5c/webmcp ca5f32e64）；判别记录（一级/二级判别，kernel/影子/flip 全排除）。**移交归引入提交会话修复**（帧变体语义在协作线；我方暂停避免撞车）。
- **A/B 纪律修订**：bug 修复前所有 bilibili A/B 数据含断连污染（多窗基线 4040-4118 也受染）——**bug 修复前的 loadMs 对照全部降级为参考值**。后续 A/B 恢复条件：协作线修复合并后复跑。
## 追加：IPC 崩溃最终定位——帧撕裂假说（latest-wins 批帧交错）+ 修复归属定稿（2026-12-25）

- **帧身份破译**：330-478KB 崩溃帧 hex 头 `13 00 00 00 00 00 00 00` = bincode u64 tag **19 = ViewPainted(Box<PaintSnapshotParams>)**——renderer 发布的**渲染帧快照**（330-478KB ≈ 页面 HTML/图元集合量级 ✓）。载荷内浮点 RGBA 模式（00803f=1.0f/80894400=1136.0f）为 IpcFill/IpcShadow 浮点字段。
- **错误层级**：外层 tag 19 合法 → 失败在 **PaintSnapshotParams 内部字段反序列化**——「tag for enum is not valid, found 2」= 某嵌套枚举/Option 字段读到 tag=2 越界。**帧撕裂假说**（最强）：renderer publish 的 latest-wins + ImagePayloadBatch「**先于帧发送**」批帧交错——**半帧+新帧拼接错位** → 嵌套枚举 tag 读到错位字节。旁证：崩溃帧大小不稳定（330192/335394/478547）、非确定性触发（canvas 动画页）、S78 历史同病注释「流内混入异质字节」。
- **触发条件确认（二级判别链）**：ZW_JHD=1（kernel 装载、影子重建跳过）与纯 SHIM 均崩——**与 JHD 无关**；分水岭 = 远端 12 提交潮 rebase（orientation/shape-detection/payment/docwfr/webmcp 等新帧写入面）——**生产 P0，归协作线修复**（帧变体语义在引入会话；我方移交定位包：hex dump/tag 19 ViewPainted/撕裂假说/嫌疑提交清单）。
- **A 路线（wire 减负）收口（最终）**：①wire 批量——关闭（直击 0.2%）；②parse_url——回退（同批判别）；③canvas_op 4MB——**必要图片字节传输**（decode/toDataURL base64；减负需二进制协议改造，性价比低）。**wire 面无可低成本削减冗余**定谳不变。
- **loadMs 收敛最终路径（拍板包定稿）**：差距 ~3.3s 本体 = ①页面 bundle 执行（tid21528 主执行线程，load 窗 +3.5s CPU——页面 3MB JS 自身+JS glue）②渲染/合成管线（线程外）③网络连接空窗（线程外 ~2s）。可推进项 = 阶段 3 管线深化（月级）。**JHD 架构基座保留 opt-in**（等价性已证、flip 阻塞于协作线 IPC bug 修复）。
## 追加：SharedWriter 进程内串行分析穷尽——诊断复现计划定稿（ZW_IPC_VALIDATE+TRACE 联合）（2026-12-25）

- **进程内写路径静态分析穷尽**（runtime.rs with_io）：js_worker 主 transport 的 writer=`Box::new(shared_writer)`（SharedWriter 实例 W1）与 compositor-publish 线程（SharedWriter 实例 W2，from_arc 共享同一 `Arc<Mutex<Box<dyn Write>>>`）——**全部写经同一 Mutex 串行**；write 仅累积各实例独立 frame 缓冲、flush 经 Mutex 原子写出完整帧——**进程内理论无撕裂**（runtime.rs 注释「同一 stdout 锁——patch 帧原子性契约」实证设计意图）。
- **单次 write 修复后真页复跑仍崩**——撕裂窗口不在 renderer 进程内已证；**剩余候选**：①browser 侧 reader 线程与 browser 写线程的读写竞争（browser PipeTransport 同形——若 browser 的 recv 线程与 send 线程共享 reader/writer 分离实例）②renderer 内非 SharedWriter 的 stdout 直写（C 层/子组件）③**ZW_JHD_FLIP 特有帧路径**（接口层引入后页面触发的新 IPC 帧变体）。
- **诊断复现计划定稿（下一轮执行）**：`ZW_IPC_VALIDATE=1`（SharedWriter::flush 前帧序校验——「组装点破损 vs fd 级交错」区分，transport.rs 注释原话设计用途）+ `ZW_IPC_TRACE` 双侧逐帧对照联合跑 flip 形态真页 → validate 抓到第一现场即精确定位；validate 全过则错位在 fd 级（browser 读侧）→ 协作线移交升级。**工程解锁**：validate 面的修复（如帧序校验失败时丢弃半帧重同步）可能直接止血。

## 追加：IPC P0 修复验证 PASS——撕裂根因定谳 + 单次 write 修复实证（2026-12-25）

- **修复验证 PASS**（flip 形态真页 ZW_JHD=1+ZW_JHD_FLIP=1+ZW_IPC_VALIDATE=1+ZW_IPC_TRACE 全开）：**err hits=0**——零 frame deserialize failed、零 ipc reader terminated、零 validate malformed（此前每次跑必崩）。trace 尾部 **W/R 序列逐位对称**（CompositorFrame 3 帧连续往返：len 头一致）——帧管线完整。
- **撕裂根因定谳**：`send_frame` 原两次 write_all（len 前缀+帧体分离）在 renderer 内 compositor-publish 线程与主线程并发写同一管道时交错——中间插入的帧头/帧体碎片使接收端 bincode 枚举 tag 错位（tag=2 无效）。**拼接单次 write 修复消除进程内交错窗口**（SharedWriter Mutex 串行 + 单次 syscall 级写）。
- **修复提交**：`914dd0e15`（transport.rs + shadow_roundtrip 回环钉测 2/2）。protocol 323 测试全绿。
- **JHD flip 效应重测开放**：旧三窗/分离后窗 2 数据含断连污染已降级——修复后 flip 形态的干净 loadMs 数据待多窗（≥3 时段）重测（本轮 flip 形态页面完整渲染 elements=1068/pinia=object，功能正常）。
- **遗留**：bench_cdp.mjs 精简重建版 loadMs 轮询缺陷（本轮 loadMs=0——页面 load 事件轮询时序，快照面有效）——后续补齐完整指标面（byCat/slowest）。

## 追加：JHD flip 三窗 A/B 定谳——干净数据无显著效应，flip 生产决策终局确认（2026-12-26）

- **方法**：IPC P0 修复后首组干净数据。三窗独立批次（新进程+新 profile），每窗 SHIM（无 env）/FLIP（ZW_JHD=1+ZW_JHD_FLIP=1）交错 4+4 共 8 跑，同口径 navigation timing loadEventEnd（含 load handler——绝对值高于旧口径 ~4s 基线，组内对照公平）。24 跑零断连——IPC 修复在 A/B 负载下再确认。
- **结果**：窗 1 SHIM 4648 / FLIP 4517（delta -130ms）；窗 2 SHIM 4688 / FLIP 4646（delta -42ms）；窗 3 SHIM 4588 / FLIP 4810（delta +221ms）。三窗 delta 符号翻转，合并中位 SHIM ~4645 / FLIP ~4684（+38ms）——全在 ±300ms 散布带内。
- **定谳**：JHD flip 对 bilibili loadMs **无显著效应**。旧三窗「+457ms 劣化」确认为断连污染伪效应（降级处置正确）。flip 生产决策终局：**维持 opt-in（ZW_JHD_FLIP=1），不作为生产默认**——重页上无收益，此前 RFC §6.3 的缓行判断获干净数据支持。
- **离群注记**：3 跑 loadMs>5s 与 elements~1130 相关（页面懒加载未完成形态），SHIM/FLIP 两组均有（窗 3 run 3 为 SHIM）——非 flip 特有，为页面/网络波动。
- **基线注记**：同口径生产 loadMs ~4.6s（navigation timing loadEventEnd）。与 Chrome 的公平对照需同口径复测 Chrome（历史 537-648ms 为旧口径），进行中。

## 追加：Chrome 同口径基线定谳——差距 ~3.97s 终值（2026-12-26）

- **同口径复测**（navigation timing loadEventEnd，与 ZW flip A/B 完全同一 bench_cdp.mjs）：Chrome headless 6 跑 = 685/1191/666/674/699/676，**中位 680ms**（5 跑紧聚 666-699，1 离群 1191）。elements=1488 稳定——页面完整渲染。历史 537-648ms 为旧口径，量级一致。
- **公平对照终值**：ZW SHIM 中位 ~4645ms vs Chrome 680ms → **差距 ~3.97s**（生产形态，IPC 修复后干净数据）。
- **决策包终态**：①IPC P0 已修（24 跑 A/B 零断连实证）；②flip A/B 三窗无显著效应（生产维持 SHIM）；③差距本体 = 阶段 3 管线工程（渲染帧 730ms + 连接空窗 ~2s + 线程外成本，四靶点对照表已定稿）或接受现状 ~4.6s——**月级投入，用户级决策**。

## 追加：阶段 3 开工——网络定谳反转 + 布局读路径头号靶点定谳（2026-12-26）

- **网络定谳反转（靶点④关闭）**：fetch_scheduler INFO 日志解析（f3ab 8 跑）——临界路径仅 ~600ms（doc +206ms/160KB、CSS +383ms、6 JS 并行批 ~+600ms 完成、7.0MB/79 请求）。「seg1 ~2s 网络空窗」实为 **renderer 执行窗（零网络活动）**。+4512ms 起的批次 = 视频封面图（bundle 执行完成后懒加载触发）；load 后图片按 ~1.3s 节拍分批。网络传输不是瓶颈。
- **无绘制窗定谳（新仪器 ZW_WIRE_TIMING）**：compositor 首帧 t=4056ms（shim）/4121ms（flip）——0-4s 零绘制零图片零 IPC。逐回调聚合计时（SHIM loadMs 5944）：**225k 调用 / 3064ms wire 服务时间 ≈ 无绘制窗主体**。
- **头号靶点 = 布局读路径（~1512ms，窗口近半）**：`__zw_getBoundingClientRect_batch` x52=837ms、`__zw_getBoundingClientRect` x460=189ms、`__zw_get_computed_style` x15=261ms、`__zw_get_computed_style_by_handle` x10=225ms——gBCR/gCS 每次强制 style+layout 重算；与既有「双布局」结构肥肉（worker pending 视图 × 渲染管线 mutationrender 各算一遍）吻合。次席：parent 229ms/75.9k、query_all* ~430ms、child_nodes 176ms。
- **flip 无效应机理闭合（调用级）**：parent 调用 75,875→46,354（flip 本地字段红利 -30k）但 `gBCR_batch` **837→1165ms 反增**（flip 布局簿记成本反超）——净持平。与三窗 A/B null 定谳互证；flip 优化面与 load 窗成本结构错位（读字段红利 vs 布局读成本）。
- **仪器改进（随本轮提交）**：①trace_frame 加进程相对时间戳（ZW_IPC_TRACE 窗分布分析）；②`ZW_WIRE_TIMING=<path>` 逐回调类型聚合计时（count+累计 ns，5000 次落盘）——env 门控零成本路径不变。
- **阶段 3 攻击序列（按本轮数据）**：①布局读路径——双布局统一（worker pending 视图并入渲染管线布局）/ RECT_LAYOUT_CACHE 失效策略收敛 / batch 内单次布局；②wire 调用面 parent/query 批量化；③flip 布局簿记反增面修复后重测。预估杠杆：①≈1.5s 级。

## 追加：阶段 3 攻击①落地——gBCR pending miss 单节点提取（hitfill 262ms→singlerect 0.024ms）（2026-12-26）

- **ZW_RECT_TIMING 分段归因**（ZW_WIRE_TIMING 之上新仪器，事件级聚合）：gBCR handler 1695-1820 次调用内——`view_ensure`（视图槽增量重放）665-816ms/369-441 次 = 最大头；`hitfill`（全量 HitTestCache 填表）2 次 = 233-262ms（130ms/次）；`h_resolve` 67-77ms；`h_clone`（160KB html 克隆/次）9-11ms；`compute`（全量布局）2 次 49-57ms。**布局本体（compute+hitfill）非主成本——视图槽每调用常数成本才是**。
- **修复①（`379e7037e`）**：pending miss 路径单节点 rect 提取（`find_layout_rect_for_node`，坐标语义与 fill_rect_from_layout_box 同源：inline_reported_rect 消费/匿名块片段盒跳过/child_origin 累计）替代 O(doc) 全量填表；svg 形状子元素（退化布局盒+viewBox 合成，M2-S201）祖先链检测保真回退全量路径。实测 miss 路径 130-262ms → **0.024ms**，h_total 1895→1190ms。loadMs 5711（基线带内，无回归；~260ms 量级收益在 ±300ms 散布带内，多窗确认待后续窗口）。
- **测试判定**：rect 过滤器 OLD（改动回退）/NEW（修复）失败集完全一致（147 passed/4 failed）——4 项失败为协作者 WIP 脏文件（paint/painter+layout-engine+font）所致，与本次改动无关。
- **下一靶点（按剩余数据）**：①`view_ensure` 增量重放 665ms——hydration 写读抖动下 mlen 每推进即重放+级联（~1.8ms/次），需增量级联或重放成本削减（深水区）；②gCS handle 路径 370-570ms/19 次（同视图槽，ensure 重放同源）；③h_view 内部未归因 ~305ms（键校验字符串比较等）。

## 追加：阶段 3 攻击②定谳——view_ensure 成本结构拆解，换代全量级联为主体（2026-12-26）

- **ensure 内部细分**（ZW_RECT_TIMING ens_* 探针，`ec0899ef2`）：`ens_cascade_full` **6-7 次 = 514-681ms（86-97ms/次全文档级联）= 视图槽成本主体**；`ens_cascade_inc` 6-7 次 = 278-349ms（增量级联 47-58ms/次）；`ens_pseudo` 16 次 = 154-166ms（伪元素注入 10ms/次——bilibili 有真伪元素面，快路径不触发）；`ens_replay`（mutation 重放）仅 43-54ms——**重放本身便宜，级联才是成本**。
- **换代全量级联触发机理**：drain 后基座换代使 `chain_prev_v` 条件断（prev_v < applied）→ `can_sync` 门（prev_ap==0 && applied==0）生产恒 false → `same_html_state` 复用检查跳过 → parse_html 全量重建 + compute_styles_for_doc_full（97ms/次）。bilibili hydration 期间每脚本轮 drain → 每轮首读全量重建。
- **gCS handle 路径定谳**：19 次 = 474-600ms，其中 ensure 全量重建分摊 ~300-450ms（与 gBCR 同源），自身 tail（consult 链 + 串化）~150-200ms；`gcs_echo` = 0（width/height used-value echo 未在装载窗触发——原假设否定）。
- **伪元素面缺席快路径**（`ec0899ef2`）：inject_pseudo_text_nodes 谓词 O(styles) 判定无 ::before/::after 条目即 no-op——bilibili 有真伪元素面不触发（零收益零回归），对无伪元素页 ~10ms/次红利。pseudo 过滤器 32/32 通过。
- **下一大项（结构性，高风险需 WPT 背书）**：drain 后首读全量重建的削减——chain/sync 条件深化（same_html_state 复用门的 can_sync 放宽为序列化等价验证已具雏形 2230-2257 行）或 compute_styles_for_doc_full 增量化。该函数为 s168/s402/刀75 正确性雷区，改动须附常驻 WPT/reftest。

## 追加：same_html 复用门放宽实验——等价面零回归，bilibili 结构性不触发（2026-12-26）

- **改动**（`bfeeee7c3`）：①same_html 复用门与 drain-sync 门分治——`css_sources_match`（CSS 源 ptr_eq + scopes 空）取代 `can_sync`（prev_ap==0 && applied==0 过严约束）进入序列化等价检查；②移除外层 `prev_html == html` 字符串相等检查（drain 后基座字符串必然已变——正是 chain 断因，该检查 categorically 阻断 drain 场景；真等价门 = 内层 `pdoc.outer_html(pdoc.root()) == html` 逐字节验证，验证失败回落全量重建兜底不变）。
- **等价面证明**：全量 engine lib（4993 tests）OLD/NEW/V2 三态失败集完全一致（116 failed/4875 passed——116 项为协作者 WIP 脏文件 + 环境面基线，与本改动无关）。
- **结构性结论（诚实）**：bilibili 实测 `ens_cascade_full` 放宽前后均 6 次/535-557ms——**复用在 bilibili 结构性不触发**。根因：字节等价复用要求视图 doc 在 drain 时刻已重放全部 pending；bilibili hydration 写读交错下视图总是滞后（写后未读的 mutation 未进视图 doc）→ outer_html 等价验证恒失败 → 全量兜底。放宽门对「读后即写尽」纪律的页面（视图常新鲜）有效，对 bilibili 无效。
- **500-700ms 杠杆的真实现路径**（下一阶段，均需 WPT 背书）：①drain 时同步视图——drain 通知携带增量，视图 doc 补齐滞后 mutation 后即满足等价（跨线程消息面）；②语义 diff 替代字节等价（DOM 结构 hash 比对，容忍序列化伪差）；③compute_styles_for_doc_full 增量化（全量级联 97ms/次本体削减）。

## 追加：fix① loadMs 同批回退对照 A/B——仪器级 260ms 节省不可分辨（2026-12-26）

- **方法**：二进制级回退对照（同批交错，fix① 三文件 checkout 到 `379e7037e~1` 态重建 vs HEAD 态重建，各 3 窗，同机同时段）。
- **结果**：OLD（pre-fix①）5871/5794/5447 中位 5794ms；NEW（fix①）5818/5753/5384 中位 5753ms——delta **-41ms，远小于仪器级 260ms 节省，散布带内不可分辨**。
- **预期校准（重要方法论结论）**：worker CPU 份额节省 ≠ loadMs wall-clock 收敛。hitfill 260ms 节省发生在 2 次 miss 的 worker 处理时间，不在 load 关键路径 wall-clock 上——**load 窗 ~3.9s 的主体是页面 JS 串行执行链上的 wire 调用延迟累积（225k 次 round-trip latency），非 CPU 吞吐**。后续优化以「降低串行链单调用延迟」为准绳（per-call latency vs 批量吞吐），CPU 份额指标仅作次要参考。
- **推论**：view_ensure/gCS/query 的 per-call 延迟削减（如 view_ensure 2.2ms/次的级联延迟）比总量份额更贴近 loadMs 收敛；批量组包/流水线化（ amortize round-trip ）是结构方向。

## 追加：drain-site 视图同步设计分析（下一大项施工图，未实施）（2026-12-26）

- **drain 架构事实**（callbacks.rs 711-759）：队列 append-only 全史 + `MUT_APPLIED_CURSOR` 脚本间推进（发布点=run_page_scripts/execute_script_with_dom/dispatch_dom_event_inner 等）+ `bump_mut_drain_gen` drain 站点递增（渲染进程 js_worker/user_actions/apply_recorded_mutations）。**drain 与视图槽同线程**（worker）——同步无需跨线程消息（原设想修正）。
- **同步可行性**：drain 站点时视图槽若活跃，重放 `queue[slot_v..applied]`（已 drain 未进视图的滞后段）+ 增量级联 + 槽键更新（v→applied, g→新 drain_gen）→ 视图 doc == renderer DOM → 次读 same_html 字节等价通过 → 增量重放+增量级联（97ms 全量重建消除）。
- **复杂度雷区（本会话不施工的原因）**：①drain 后快照 html **异步发布**（re-render 后 SetDomSnapshot）——发布窗内读见旧 html + 新 drain_gen，全量重建路径 parse(旧 html)+重放 [applied..len) 的窗簿记与同步后的槽键交互需重验；②队列 clear+regrow 形态（load_html/脚本边界）与 append-only 形态的分支语义；③s168/s402/刀75/baidu3 既有修复面密集——baidu3 两测试在当前脏树基线即失败（协作者 WIP），须干净树+WPT 循环验证。
- **施工清单（下会话）**：①干净树采 baidu3/drain 域测试基线；②`sync_view_slot_at_drain` 实装于 bump_mut_drain_gen 权威站点清单；③发布窗语义验证（同批回退对照）；④bilibili 探针复测 ens_cascade_full 归零 + loadMs 多窗。

## 追加：same_html 复用机制首次命中——重放基 applied 化 + 滞后定谳（`bf07e71be`）（2026-12-26）

- **正确性修复**：重放基 `pending_from(0)` → `pending_from(applied)`——修 V2 门放宽引入的 append-only 队列形态双重应用隐患（doc 已含 [0..applied) 效果时从 0 重放会重放全史；clear+regrow 形态 applied==0 行为逐字节不变）。全量 lib 失败集与 116 基线零差异。
- **复用结果探针定谳**（bilibili 装载窗）：`reuse_attempt` 6 = `reuse_byte_ok` 1 + `reuse_byte_fail` 5——**复用机制本身工作正常（1 次命中走增量成功）**；5 次失败根因 = **视图滞后**（写后未读 mutation 未进视图 doc → 字节等价验证败 → 全量兜底）。
- **完整收敛路径闭合**：滞后消除 = drain-site 同步（施工图已入档）→ 视图 doc 在 drain 时补齐 → 次读字节等价 → 增量重放+增量级联（重放基已修正）→ 97ms×6 全量重建消除。本轮重放基修正为该路径铺平最后一颗语义钉（append-only 形态正确性）。
- **本轮 loadMs 5455ms**（基线带内下沿，单窗）。全程改动经全量 lib 116 失败集对比零回归 + guard PASS。

## 追加：drain-site 视图同步实装尝试——真页功能回归，已回退（2026-12-26）

- **实装方案**（未推送，已回退）：`sync_view_slot_at_drain`（重放 [slot_v..recorded.len()] + collect/apply/增量级联/伪元素重注入 + 槽键换代 g→new_gen/v→0/ap→0）+ 主循环线程 stash 移交（drain 站点 page_scripts 在主循环线程，HANDLE_VIEW_CACHE 为 worker 线程 thread_local 直调空槽——首版直调 drainsync 零计数实证）+ ensure 头部单咽喉点弹出 + 槽代邻接防御（*g+1==new_gen）。
- **结构指标半成功**：drainsync_ok 4/4 命中（24ms/次）；ens_cascade_full 7→4、reuse_byte_fail 7→2——全量重建频次确降。
- **功能性回归（回退根因）**：真实页 elements **1797-1882 → 1214/1233（2/2 连续）**，loadMs 5853-6030 上升——跨 drain chain 服务了不一致视图（增量级联跨 drain 的样式/几何正确性破缺），页面渲染分支中断。回退后 elements 恢复 1797、loadMs 5685（基线带）。
- **关键教训**：①**全量 lib 失败集（116 项）未能捕获该回归**——lib 测试不覆盖真页跨 drain 交互模式，**真页 elements 快照必须纳入常驻验收面**（bilibili 装载 elements ~1800 为稳定带）；②baidu3 gen-guard 的存在理由（跨 drain 视图延续语义险恶）获真页实证——gen 换代断链是防御性设计而非可优化冗余。
- **drain 滞后问题的剩余路径**：①compute_styles_for_doc_full 增量化（97ms/次本体削减，不跨 drain 语义——风险面最小，下会话首选）；②sync 方案需以 per-node 样式校验（不再信任构造等价）重设计——成本高；③接受现状（全量重建为 drain 语义的防御性成本）。

## 追加：目标③定谳——全量级联 97ms = StyleSystem match 残差（既有优化层后）（2026-12-26）

- **级联细分定谳**（新仪器 `ZW_INNERTEXT_STAGE_FILE`，`37b6313fa`；原 stderr 面不转发 browser stderr 实证）：7 次全量级联 = `match_ms` **72-85ms（主体 ~93%）** + `memo_ms` 3-25ms（首代解析+后续克隆，已记忆化）+ `collect_ms` 0——**sheet 解析与收集已优化归零，97ms = persisted StyleSystem 全量级联（选择器匹配+级联）的既有优化层后残差**。
- **StyleSystem 既有优化层盘点**（style-system/src/lib.rs）：CascadeCache（哈希桶+完整序列比对，容量 8192）、候选提示桶（universal/id/class/tagged/hinted+univ_hinted/univ_attr 普查静态量）、S11 元素样式键缓存三态（perf-mem bilibili 装载轮）、impl-010 压缩方向注释（walk=匹配收集 76%/rest=24%，候选数×单候选判定成本模型）——72-85ms 为这些层之后的残差，进一步削减 = style-system 研究级工程（impl-010 候选压缩方向），非快手术。
- **目标③结论**：「全量级联增量化」在本仓语境下不成立——级联已带 CascadeCache 与增量变体，97ms 为残差。load 窗 ~3.9s 的 match 段削减移交 style-system RFC 流程（impl-010 候选压缩）。
- **协作区事故说明**：本轮 `32d4f80ad` 推送将协作者 computed_style.rs 工作树中间态（timeline-trigger 序列化臂删除——其重构进行中）一并带上 main（`git add` 整文件 + cargo fmt 全文件重排所致）。验证：编译自洽、全量 lib 失败集与 116 基线完全一致（timeline-trigger 相应测试基线即失败）。**教训：多会话同仓下 `git add <整文件>` 会连带协作者 WIP——待协作者重构完成后此中间态自然补齐；后续整文件 add 前须 diff 审查非本工位改动。**
