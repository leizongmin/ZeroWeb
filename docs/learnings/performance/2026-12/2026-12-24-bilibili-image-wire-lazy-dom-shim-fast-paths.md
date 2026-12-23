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
