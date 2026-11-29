# 刀84 收账：t84 双 perf-ceiling 收敛（s10k94，2026-11-29）

刀体两文件：`crates/engine/src/js_dom_shim/part06.js`（刀84-a doc proxy trap `_zw` 前缀豁免）＋`crates/engine/src/js_dom_shim/part05.js`（刀84-b NA collect gEBI 走查负过滤）。判读域二进制：release runner 修复前 `e8787ef58b14cb87…`（刀83 链域）→ 84-a 后 `e212052d587a5a0c…` → 84-b 后 `7f5a1c5ce7e22340…`（solo 全绿判读域）。探针页 14 件（zz-k84-prof.html、prof2..14，gitignored）跑后已删。

## 门位与判据

`t84_overlay_cache_regression.rs` 两 perf-ceiling（11-20 校准预算，t84 自该日后本 clone 无全绿记录）：

- `t84_named_register_backlog_perf_ceiling`：t_na < 700.0ms（debug）
- `t84_pending_overlay_append_superlinearity_ceiling`：t_late ≤ 6×t_early+80.0 且 total < 1200.0ms（debug）

## 病 A：createElement per-op O(树) 税＝doc proxy trap `_zwCERegistry` 全树扫描（刀84-a）

归因链 12 发探针（solo，`ZW_SCRIPT_TIMEOUT_MS=300000` 看门狗覆盖，每测量组独立 test() 分段产出）：

1. prof3 时钟直测：Date.now 粒度 ~1ms 正常，performance.now 已证 0ms 便宜——排除时钟量化伪象。
2. prof4 活集判别：税 ∝ 活树节点数（3000 活集 19.6ms/op），非总创建数、非 GC——缩小到「与活树线性」的路径。
3. prof5 属性读 vs 调用：普通属性读免费——排除 element proxy 读面。
4. prof7 GC 判别：对象活集不抬税——排除分配/GC 债。
5. prof8 工厂分面：createTextNode/createComment/createDocumentFragment/detached doc 全免费，主文档 createElement 专属——缩小到主文档 create 路径。
6. prof10 native 直调：`__zw_create_element` 200 发 0ms（HANDLE_COUNTER＋mutex＋mutations push 同形状五工厂全免费）、canvas 快——排除 native 回调链。
7. prof11 doc miss＋gEBI：随机 `__zw` 键读 0ms、gEBI 34ms/op——暴露 gEBI 无索引走查（独立刀位）＋对照臂踩 `__zw` 豁免的假对照教训（对照臂必须与被测键同前缀族）。
8. prof12 精确键定谳：`document._zwCERegistry` 200 读 3879ms（19.4ms/读 @3000 节点）＝create 税主体。机理：`_zwCeDocDefault`（part03:13932）CE 域解析首读 `doc._zwCERegistry`，主文档从不被盖 own 槽（写点全在 iframe doc part04:1852/1889 与 shadow root wrapper）→ doc proxy get trap（part06:12124）的 named-snapshot 全树扫描门有 `__zw` 前缀豁免（R262/R350/R351 先例）无 `_zw` 前缀豁免，每读付全树扫描。

修复（part06 get/has trap）：豁免门扩 `_zw` 前缀姊妹命名空间（读走 `t[prop]` 返 undefined，`_zwCeDocDefault` 落 `doc === globalThis.document → globalThis.customElements` 既有分支，解析结果不变）。

战果：create 19.6→**0.01ms/op**；backlog 构建 25,665→**464ms**（55×）；prof12 ceRegistry 3879→**0ms**；overlay 门 1667.6→135.1ms（过门）。语义核查：dom 语料无 `_zw` 前缀 id/name，唯一 `document._zw*` 读是自家探针页——豁免零语料影响。

## 病 B：树内元素得名 per-op O(树)＝NA 注册缺席臂 gEBI 全树走查（刀84-b）

84-a 后 NA 门仍红（14563→4337.5ms，需 <700）。归因链：

1. prof13 append 分面（3000 活集）：预创建直插 8ms/200 ＝ append 本体免费；分离容器 33/200 ＝ 树内记账免；insertBefore 同 append；移动既有节点 2950ms/100 ＝ remove/move O(n)（不在 t84 门内，挂账病 A′）。
2. prof14 id 时序：id＋活树两序（先 setAttribute 后插 1467ms、先插后 setAttribute 1606ms）vs id＋分离容器 33ms vs 无 id 28ms——税在「树内元素 id 属性变异的 named 视图更新」，与插入/attr 两序无关。
3. 代码定位：`_zwNAAttrChanged`（attr 面）与 `_zwNADynamicSync` addFlat（childList 面）两挂点汇 `_zwNARegisterName`；缺席臂 `_zwNACollectMatches` 首行 `document.getElementById(name)`＝querySelector('[id="…"]') 无索引全树走查（prof11 实测 34ms/op，t84 树形 ~21ms/op≈每 op 总账 21.7ms 主体）。arm D 快＝`_zwDocContains36` 门拦 register；arm E 快＝无候选名不进 register。

修复设计（part05，负过滤可证等价）：named 载体账本 `_zwNAIdOwners`（候选值→载体元素集合）——

- 播种（每执行期至多一次，普通模块 var 随 shim 重执行重置——缓存 host 视图 id 载体，换代必过期，与 `_zwNAInstalledStore` 持久语义相反）：querySelectorAll('[id]') 全量枚举＋R125 `_zwPendingAddedById` 预记（pending 载体不在 host 视图，apply 后才可见）。
- 增量入账挂既有两挂点候选名计算点（attr 面 `_zwNAAttrDynamicSync` 注册门、addFlat 收集处），零新增属性读；只增不减，失真条目使过滤判不成立回退走查。
- 过滤门（`_zwNACollectMatches`）：账本示唯一载体且该载体必由既有通道采得（extra 直传，或仍在 pending 集——pending 扫描谓词 `_zwNAElemMatches` 与入账候选名同源必命中）时省略 gEBI 走查；任一不成立回退走查。走查命中只可能是该载体自身（host 视图 id 载体已全量入账：parsed 面播种＋script 面增量）→ push36 去重使走查零贡献，命中判定语义不变。容量 >8192 弃用恒走查（防 O(注册×树) 重播种）。

已知窄缝（记载不闭）：播种后经 document.write 类解析插入且从不触发两挂点的 id 载体不入账，此时唯一载体假象可漏集合升格——语料 named-access 页静态＋尾脚本形态不触发，电池判读兜底。

战果：prof14 idBefore 1467→**116ms**、idAfter 1606→**151ms**（残余 ≈pending 扫描＋`_zwNAUnregisterEl` O(200²) 尾项＋播种 ~25ms 一次性）；prof12 面（刀84-a）回归复跑 ceRegistry=0/div=1 恒。

## t84 solo 全绿（判读域 `7f5a1c5ce7e22340`）

- na-perf：14740.5（候选记录）→ 14563（84-a）→ 4337.5（84-a 后残）→ **218.2ms**（84-b），门 <700 ✓
- overlay：early=40.7 mid=90.6 late=8.9 total=**140.2ms**，门 total<1200＋late≤6×40.7+80 ✓
- 语义 4 测试全绿：named_access_late_attribute_grant／pending_splice_view_consistency／same_id_tree_order_after_insertbefore_move 等——负过滤不破 NA 语义。

## 挂账（不在 t84 门内）

- 病 A′ remove/move O(n)：prof13 MOV 2950ms/100（removeChild 12ms/op、移动既有节点 29.5ms/op），疑 childNodes 数组 indexOf+splice。
- gEBI 无索引全树走查：34ms/op @3000（querySelector('[id="…"]') 主路径）——applied-tree id 索引独立刀位。
- ZW_V8_MAX_SEMI_SPACE_MB 调参臂备用（T117 G2 先例）。

## 电池

chain84 四腿（08:14:18–08:30:52Z，EXPECT bin `aba7b2e8c0b388edbf442c07d3c8330f`＝已推 aa526e33a 域树净重建〔含 css 流刀169 差量〕；四腿 md5_pre==md5_post 恒等；CHAIN84-EXIT=0）：

- san 773P/5F/0T：计数恒等（5F＝既有挂账面 parseHTML 2＋inert 2＋SMIL 1）。
- dom 59,107P/1,550F/3T：F 多重集 comm **ADDED=0**（负过滤＋trap 豁免零语义伤）／REMOVED=4 恰为刀83 已删 zz-k83 探针 Fail 行；T 名册逐行恒等（Range-mutations 双页截断族＋cross-origin-named-access 挂账页）；ΔP+586 逐页闭合＝Range-mutations 截断带 +606（dataChange +339／replaceData +267，刀83 同族 −362 振荡带内）− 刀83 探针 Pass 行 −20＝**+586 精确闭合**，22 个差分页全部归因、零未知页。
- tt 2,288P/14F/18T：计数与 F/T 名册逐行恒等。
- ref：Layout 521/521＋Text 204/204＝725/725 恒等。

