# s10k87 · 刀75：handle gCS 视图 post-drain 窗口身份回植——cssom-1「强制样式更新」缺口闭合

日期：2026-11-28　分支：main　bin：`aea2ab01a434622fd8907279e8edc4e3`（工作树 cargo 直构）

## 根因链（探针插桩定谳，全链闭合）

帧驱动 rAF（刀74）揭显的 Element-getAnimations-dynamic-changes 3F＋both-at-once 1F：

1. **写**：动态元素（`createElement` 产物，`__zwHandle` 身份无 `__zwSelector`）的 `el.style.X=` 经 shim `__zw_set_style_handle` 推 `DomMutation::SetStyleOnHandle` 进共享队列（append-only）。
2. **拍**：`waitForFrame` 帧驱动臂让位 runner 循环 → beat drain apply＋推 `MUT_APPLIED_CURSOR`（append-only 不删条目）＋drain merge 发布正置 handle→位置 selector 表（`FORWARD_HANDLE_MAP`）＋`dom_html` 重序列化烘焙（动态元素落基座、**不带 handle 标记**）。
3. **读**：`getComputedStyle(div)` shim 无 sel → handle 通道 `__zw_get_computed_style_by_handle` → `ensure_handle_view_slot` 视图重建：parse(烘焙基座)＋权威 applier 重放 pending 窗口 `[applied..count)`＝**只含 swap 写**——`Create*` 在 applied 前缀不在窗口，applier 批内 ephemeral handle 表空 → `SetStyleOnHandle` 批内失配**静默丢弃** → nid 解析 nodes miss → forward 回锚位置 selector 命中烘焙基座 → 级联＝**写前态**（K75P1 读回 `anim1, anim1`＝setup 值非 `anim1, anim1, anim1`；K75P2 color 读回 red 非 blue）。
4. **OFF 臂新鲜机理**：折叠钟 stub 无 mid-script drain → cursor 恒 0 → 窗口 `[0..count)`＝全队列 → `Create*`＋写同批 → handle 链批内自洽 → 新鲜。＝既有缺陷被 OFF 快照换代时序掩蔽，刀74 帧驱动揭显。

违规语义：cssom-1 §dom-window-getcomputedstyle「返回前强制样式更新」（WPT 通用写后读契约）。

## 插桩取证（临时打点，已移除）

`ensure_handle_view_slot`／`computed_style_by_handle` K75DBG 打点单页跑：

- K75P1 读取点：`applied=28 sv=30 dg=1 vg=3 fw=1` → `nid miss in nodes; fwd_sel=Some("html:nth-child(1) > body:nth-child(2) > div:nth-child(3)")` → out `anim1, anim1`（stale）。
- K75P2：`applied=70 sv=73 fw=2` → color `rgb(255, 0, 0)`（stale）。
- OFF 形对照（同 bin）：`applied=0` 窗口全队列 `nodes=["__n0"]` 批内自洽 → 新鲜。

## 刀形（computed_style_cache.rs `ensure_handle_view_slot` 非影臂，+49/−1 两文件）

窗口重建时**窗口范围收集** OnHandle 单 handle 变体（SetStyleOnHandle/RemoveStyleOnHandle/SetAttrOnHandle/RemoveAttrOnHandle/SetTextOnHandle/SetInnerHtmlOnHandle/SetInnerHtmlOnHandleUnsafe/RemoveHandle）缺 `nodes` 的 handle 引用，经宿主正置表（`sel_handle_map_snapshot`，改 `pub(super)`）在基座 doc 上 `find_by_selector` 回定位预植 `nodes`——applier 入口从 persistent_nodes 预植 ephemeral 表（js-dom M3 R100 既有机制），窗口段 handle 链续解析，pending 写落烘焙基座对应节点。

- callbacks.rs：`sel_handle_map_snapshot` `fn` → `pub(super) fn`（唯一可见性改动）。
- **窗口范围**（非全表扫描）的回归教训：初版 unconditional 全 forward 表×find_by_selector 每重建扫描，Element-getAnimations.tentative 被推过 30s 页内限（state 22 tests 全 reported 完成形 T＋真钟动画相伪影 finished/keyframes-later 假失败 6F/1T，复跑 2/2 确定性）→ 收窄到窗口引用（通常 ≤ 数条，miss 才付 selector 匹配）→ 页回 18P/4F/0T。
- s402 shadow 森林臂自携切片重放补面（`shadow_forest_mutations`），不在本刀域。
- forward 未发布（fw=0）时零种入，行为同旧（'' → shim inline 回落链，s161 既有契约）。

## 判读（同 lineage bin solo ON 臂 vs 刀74 ON 基线 /tmp/s10k86-k74-family.log 845P/451F/7T）

族面（124 cases）：**851P／441F／8T**。失败行 multiset：REMOVED 10／ADDED 0——**真回收 4**＝dynamic-changes 3（startTimes preserved／trimmed／interleaving）＋both-at-once 1；**截断伪影 6**＝event-order 全 6 子测（族跑页级 T `pending:6` 全程未上报＝页预算截断族——单页复跑完整 6F 恒等基线，非回收非回归，刀72 在案 solo/页预算截断形）。P +6＝4 回收＋截断带漂移 2（Range-噪声族同款 ±带）。

定向单页（终版 bin）：

| 页 | 刀74 ON 基线 | 刀75 |
|---|---|---|
| zz-k75-probe1 | 0P/2F | **2P/0F** |
| Element-getAnimations-dynamic-changes | 2P/3F | **5P/0F** |
| Element-getAnimations.tentative | 13P/5F/1T | **18P/4F/0T**（唯一 delta＝both-at-once F→P） |
| event-order | 0P/6F/0T | 0P/6F/0T 恒等 |

零新增失败、零页级 T 新增（event-order 族 T 为既有截断形非本刀面）。

## 下一步（刀76 候选域）

- dom 腿 census 判读（本刀在跑，engine 面变更须零漂移才收编）。
- event-dispatch 27F 残余＋event-order 6F：shim CSSAnimation 生命周期接线（currentTime/ready/pending/cancel/finish 真钟语义）——对象身份跨拍稳定本刀已顺带部分回收（dynamic-changes 3F 即身份域），生命周期事件派发仍未接线（part03.js 18538 注记）。
- Document-getAnimations 13F 排序面、CSSAnimation-* 各页。
- 挂账：tt 语料 `zz-s10k28-inline-gate-probe.html` 残留探针页（2P）下刀顺带清理；animation.rs 4407/8550 既有 clippy warning（收口轮）。
