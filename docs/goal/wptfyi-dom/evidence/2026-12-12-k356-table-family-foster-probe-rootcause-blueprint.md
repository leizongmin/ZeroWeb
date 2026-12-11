# k356 刀蓝图（面定形轮）：表族 foster 簇 ×14 三层根因探针定谳＋刀位分层设计

时间：2026-12-12 00:30-01:30（续轮席单席，探针定形轮——无代码刀，树零改动）。方法：`zz-` 前缀探针页走 testharness.rs `gap_batch1_case_skipped` 逃逸口（`zz-k356-probe.html`，P1-P10 十探针每案 `assert_true(false, "PX DUMP "+JSON)` 强败携带诊断——runner 丢 Pass 消息，诊断必须 ride Fail 行）；solo 页过滤发射 frozen bin zwpt-K355v3（66400d77，k355 落库字节），日志 `/tmp/k356-work/probe1.log`（10F/0P，设计使然）。探针页已 sweep。

## 探针判读（Fail dump 逐案）

| 探针 | 形 | dump 关键值 | 判读 |
|---|---|---|---|
| P1/P3/P5 | 静态 `<table><span>`／裸 text／sanitizer rwc-span | 均落位 table **前**：`<span>inner</span><table></table>…`／`x<table></table>` | foster parenting 解析层**已正确**（zero_dom html5ever fragment parse） |
| P2 | 静态 `<table><script>` | `ran:2` | **层 A 双执行**：无任何移动手参与即 ×2 |
| P6 | shape-1（script move_table） | `moves:1, elsewhere:"null"`，parent 多留 `text<b>bold</b>` | **层 B token 序**（script 执行时 table 未落位，append(null) 文本实证）＋**层 C 丢弃缺失**（应丢 text/bold 未丢） |
| P7 | shape-2（双 script move+restore） | `moves:2, restores:2`，elsewhere 双 table | 层 A ×2（双 script 各执行两次）＋层 B |
| P8 | shape-3（detach+marker-range） | `detachRuns:2, tableAtDetach:"null"`，writeErr=HierarchyRequestError "…into a Document" | 层 A ×2＋层 B＋既有错误路径已产（ref detach 后接收者错误面另查） |
| P9 | `<template for="m">` patch | `oldKept:true, newApplied:false`（`<?end?>` 落 `<!--?end?-->` 注释） | marker-range 机制未实现——独立缺口，shape3 的「不施」面 trivially 满足 |
| P10 | script 时序（静态表） | `tablesAtScript:1` | 静态形 script 执行时 table 已在 doc（与 P6 移动形对照） |

## 三层根因定谳

**A｜双执行臂（P2/P7/P8 实证 ×2）**：`_p15Materialize` 无 `__zwHandle` 元素 kid 重建臂（part15-positional.js:425）经 `_p15CloneSubtree`（:369）克隆子树时**丢 `__zwFragNoExec` already-started 印**（`_p15ParseInert`→`_p15Stamp` 递归盖印）→ 引擎插入自动执行①＋walker `_p15EvalScripts(_collectScripts([kidF]))` 再执行②。波及面不止表族——**所有经重建臂落位的嵌套 script 子树**双执行；顶层 script 不受累（有 handle 直落位不重建）。修法：`_p15CloneSubtree` 逐节点保印（JS 单点小刀，全腿 dom 验证必须——嵌套 script 全语料波及）。

**B｜token 序 vs doc 序（P6/P8 实证）**：批解析产全片段 kid 表（doc 序），`_p15Flush`（:1102）逐 kid 插入+script 即刻执行。spec 逐 token：`<table>` token 先建元素插入 doc，再 foster 后续 token 的 span/script（script 执行时 table 已在 doc——与 P10 静态形一致）；我方 foster 使 script kid 排在 table kid **前**，walker 依 doc 序先执行 script → `querySelector("table")=null`（P6 elsewhere:"null" 文本节点＝append(null) 实证；P8 tableAtDetach:"null"）。shim 侧不可修：「A\<table\>」与「\<table\>x」doc 序相同 token 序不同——需解析层 per-kid token 序元数据。解析链：`_p15ParseInert`→`__zwSanBridge.fragmentAddedUnsafeInert`（part05:11368）→`_zwFragmentAddedUnsafe`（:10785）→`_zwMBuildBodyTree`（part03:37375）→Rust `parse_html_subtree_deep_json*`（js_dom_bridge.rs:4652/4764）→`zero_dom::parse_html_fragment_with_scripting`＋`deep_entry_json`（JSON 只载 tag/attrs/id/cls/ns 节点形状，无序/位元数据）。

**C｜foster 位失效丢弃（P6 实证）**：script move_table 把 table 移走后，后续 text/bold 的 foster 目标（table 前位）消失——spec 静默丢子、流不 error（期望 `<span></span><script>…</script>after`）；我方保留于 parent。需 per-kid foster 落位目标元数据＋walker 验位丢弃。shape3 走既有 foster 错误路径（P8 writeErr HierarchyRequestError 已产），残面为接收者错误域（"…into a Document"）另查。

## 刀位分层（下一轮实现）

1. **层 A 小刀先行**：`_p15CloneSubtree` 保印 `__zwFragNoExec`——预计翻绿静态形 ×2 族（P2/P7/P8 的双计数）＋可能全语料涟漪（嵌套 script 双执行修复），dom 全腿＋tt 保险腿双判读。前置：prepend 席 part15 cross-realm+adopting 小刀收口签名后动 part15（同文件分域序）。
2. **层 B+C 跨层刀**：`deep_entry_json` 扩 per-kid `{tokenOrd, fosterTarget}` 元数据（Rust parser 侧）→ part15 `_p15Flush` 双序调度（插入 doc 序、script 按 token 序）＋foster 位失效验位丢弃。工作量大、横跨 zero_dom/bridge/shim，独立成刀。
3. **P9 template-for**：marker-range 机制独立缺口另立（非本簇 14F 依赖）。

预期收益：表族 ×14 中层 A 独立可收静态形子集；层 B+C 收满族。k353 递延 id 组 `:not([id])` 仍候选并行。

## 勘察增量（01:33 实钟，层 B/C 实现前置定谳）

1. **树形状本身已错（层 B 加严）**：批解析（html5ever `parse_fragment`，crates/dom/src/parser.rs:72）在 script-副作用形态下烧死静态 foster 结果——spec 运行态 text/bold token 在 script 副作用**之后**处理（落点由副作用后状态决定），批解析树 [script,text,bold,table,after] 与运行态树形状不同。shim 侧任何执行序调度都无法复现——层 B 必须解析层发射 token 序＋shim 按 token 序重放插入。
2. **drop 非 follow（语料钉死）**：shape1 断言 parent 串无 text/bold；shape2 断言 `elsewhere.innerHTML === "<table></table>"`——table 移入 elsewhere 后 foster 内容**不跟随**（落点逃出流域 → 静默丢，测试名「children … are dropped, without erroring the stream」）。层 C 验位丢弃的判定＝重放时 foster 落点在流域外 → drop 不 error。
3. **发射点可行**：`DomBuilder`（parser.rs:226）是本仓自有 TreeSink 实现，回调序＝token 序（`create_element`/`append`/`insert_before`/reparent 系逐回调触发）——fragment 特化路径 side-table（NodeId→`{tokenOrd, fostered, fosterTarget}`）逐回调记账即可，`into_document` 侧携带或 Document 扩字段；消费端 `deep_entry_json`/`deep_entry_json_unsafe`（js_dom_bridge.rs:4969/4849）双臂同源加字段。只读勘察，未动码。

## 判读收账（02:5x 实钟，连刀落库 fix 1eeab5850＝rebase 后终哈希）

**刀面三层全落＋两处配套补刀**（验证探针定位的引擎既有缺口，被真移动首次显影）：

1. **层 A**：`_p15CloneSubtree` 对 SCRIPT 克隆保 `__zwFragNoExec` already-started 印——重建臂嵌套 script 单执行（P2 `ran:2`→`ran:1` 直证）。
2. **层 B**：zero-dom `DomBuilder` 侧表 `TokenMeta{ord, fostered, foster_target}`（记账点＝`append_based_on_parent_node`，html5ever foster parenting 唯一入口），`Document::token_meta` 携带；bridge `deep_entry_json_unsafe_m` 发 `to`/`f`/`fid` 三字段（**仅 opt-in 流式物化底座条目**，常规深条目零字节增量）；part15 `_p15Flush` 顶层按 token 序重放＋`_p15Materialize` shell-first 子级重放（`__zwP15ScriptsDone` 防重执行）。parse_fragment 调用行同步（`TokenMeta` 默认空表＝非流路径零行为）。
3. **层 C**：foster kid 解位 target 活父非流容器＝流域逃逸静默丢（spec「children … are dropped, without erroring the stream」钉形），流不 error。
4. **配套① foster 元数据下放**（part13 `_zwSanFilterList` unwrap 就地 splice 臂）：E1 dump 定谳 rwce 解包时 foster 元数据在 span 皮上、子无——不下放则子按普通 token append 滞留（shape1 text/bold 滞留残面根因）；修＝子继承 `__zwF`。
5. **配套② `_appendVariadic` R51 移动出视图回撤**（part05 handle 臂）：appendChild trap 有完整回撤而变参 append 缺（D7 隔离探针钉形＝纯 createElement 链 `p.append(t)`→`e.append(t)` 后 p 的 childNodes/innerHTML 恒见已移 t）；修＝appendChild trap 同款对偶（旧父 registry 剔除＋removed record）。
6. **配套③ prepend 锚序贯回落**（part15 flush 插入臂）：lastIns 被批内 script 移出容器时旧 if/else 直落尾插（Prepend shape1 `...after<span></span>` vs 期望 `...after 前插`）；修＝lastIns.nextSibling 失效（null/异父）回落创建时参考子 ppFirstS＋锚位校验。

**判读四臂**（bin `zwpt-K356` md5 `5de8113478ee615c41fd026647d2c261`，树冻结 tree-frozen-k356.md5，judge regression_rows 门）：

| 臂 | 结果 |
|---|---|
| verify 探针（zz-k356-verify.html，6 探针本地不入库） | 6/6 绿（P2/P6/P7/P8 目标＋P1/P10 回归哨） |
| 语料 solo stream-insertion-logic | 135P/18F→**148P/5F**（净 +13P/−13F；表族 14F 收 13） |
| dom 全腿 | 2973P/434F/7T→**2992P/421F/7T**（+19P/−13F，changed=2/89＝目标页＋新验证页 +6P/0F NEWIN 记账），**regression_rows=0** |
| tt 保险腿 | 2963P/19F/16T **changed=0/180 全恒等**；风险页 7 页逐位恒等 |

余 5F 全残面挂账：adopting×3＋cross-realm×1（prepend 席认领面）＋document-element×1（`streamHTMLUnsafe: replaceWithChildrenElements foster parent before a table that became the document element`——doc.replaceChild 接收者错误域 got=undefined，非本刀面）；P9 template-for marker-range 独立缺口未动。deep 嵌套 foster 与跨写 foster 上下文 part15 FIXME 在注。
