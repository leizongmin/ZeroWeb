# k444 候选刀侦察：Range×shadow 24F ＋ event-listener-not-fully-active 6F

- 席位 3d38c415，2026-12-19。只读侦察，未触碰任何刀面字节。
- 证据基线：k442c 电池 r1 b 腿 fset/log（bin 3c3a63e5），A 腿逐页恒等（双臂一致，非 wobble）。
- 计数勘误：Range×shadow = **24F**（控制面「~24F」吻合）；event-listener-not-fully-active = **6F**（控制面记 4F 系误记：target.html 4＋adopted-node 1＋navigated 1）。

## 簇 A：Range.expand 方法缺失 — 13F

页：`dom/ranges/Range-expand-shadow.tentative.html`（13/13 全红）。

- 事实：`expand` 在 shim（part01–16 全文 grep）与 Rust `crates/dom/src/range.rs` 均不存在；全部子测在 `range.expand(unit)` 处 TypeError。
- 页结构：2×3（word/sentence × before-host/flex-box/after-host）＋4（word/sentence/block/document × inside-shadowRoot）＋video＋nested-closed＋display:none。
- 断言形态：10 个只断言 **containment**（start/end `getRootNode()` 不换树）；1 个断言 `range.toString() === 'world'`（after-host 面）；1 个 display:none 不崩（端点恒 `(hidden,0)`）；1 个嵌套 closed shadow 不穿透。
- 修形：shim Range 面实现 `expand(granularity)`，粒度 word/sentence/block/document；核心纪律＝端点移动**不得跨越 getRootNode() 边界**（word/sentence 的文本段搜索只在当前树的文本内走；block 取同树块级祖先界；document 取当前树整棵）。Chromium 参照 https://issues.chromium.org/issues/567936269 ；规范锚实现时再钉（expand 的标准文本与 Chromium 行为差异需落实现注释）。
- 风险：低（新方法面，零既有语义改动）。注意 R203 钳制/正向化既有约定兼容。

## 簇 B1：Selection.setBaseAndExtent in-doc 门把 shadow 内节点当 detached — 6F

页：`Range-extractContents-around-shadow.tentative.html` 2F、`Range-deleteContents-around-shadow.tentative.html` 2F、`Range-cloneContents-around-shadow.tentative.html` 2F。四页同构：`getSelection().setBaseAndExtent(light 文本, offset, shadow 内文本, offset)` → `getRangeAt(0)` → extract/delete/clone 断言。

- 根因（已证；**v2 订正 2026-12-19：病灶＝helper 分支 21315–21316 的 `_zwNodeContains` 调用，非 else 分支 inline 循环**——21314 `typeof` 守卫恒真（part01–06 同 IIFE 作用域＋part03:22654 顶层声明提升＋他站点裸调用行为证明），v1「实勘订正」的「未走 helper」系静态误读；helper 纯 parentNode 上行在 ShadowRoot 断链 → `_inDocF=false` → 21323 `this._ranges = []` 静默清空 → `getRangeAt(0)` 抛 → 外层 test 全红。else 分支 21319/21321 为同缺陷死代码，同刀替换防复活）。
- spec 语义：判定应为 **shadow-including root** 同树（shadow 内节点属于 document 的 node tree）；detached 拒绝面（WPT detachedPara 域）必须保留——只对「上行遇 ShadowRoot 跳 host」放宽，不能放开真 detached。
- 修后语义自洽性：跨树 range 的 JS extract/delete/clone 走 cac（parentNode 链）找不到公共祖先 → covered 集空 → 空转返回空 frag 且不抛——**恰为 tentative 页期望**（shadow 不动、DOM 不动、frag 空）。故 B1 预期只改 in-doc 门一处（+ShadowRoot→host 跳），三条 op 语义免费成立。
- 注意：`_zwRangeBpAfter` 跨树比较结果不影响空转结果；`_zwAttachCharacterDataMethods` 族不涉。

## 簇 B2：跨容器三 op 的不相交兄弟子树拓扑缺口 — 5F

页：`Range-extractContents-around-shadow.html` 4F、`Range-cloneContents-around-shadow.html` 1F（同页 tentative 版已归 B1）。

- decisive diff（b 腿 log 原文，case `"{<span>…</div><p>abc]def</p>"`，range=(host,0)→(pText,3)）：
  - container 期望 `<div></div><p>def</p>` 实得 `<div><span>UnassignedText</span></div><p>abcdef</p>`（**DOM 未剪**）
  - frag 期望 `<div><span>UnassignedText</span></div><p>abc</p>` 实得 `""`（**fragment 空**）
  - `docFlag.querySelector("div")` → null → `Cannot read properties of null (reading 'shadowRoot')`
- 三件套签名＝part06.js:18329 R280 注释自记的旧 miss 形（「_coveredChildren sc≠ec null → 空转」）。R280 已覆盖形态 48,x 是 **sc 包含 ec**（testDiv ⊃ paras[2].firstChild）；本失败族是 **sc/ec 在 cac 下不相交兄弟子树**（host ∥ p），R280 拓扑分析未覆盖 → 整段空转。
- 期望 frag 的语义要求（spec `dom-range-extract-contents`）：**partially contained 祖先克隆包裹**——frag 须含 host 克隆（内含被移出的 span）与 p 克隆（内含 abc 头切片），非扁平 move。现 R280 注释口径「sc 元素尾段子走 move」无祖先克隆层。
- 影响面：extract html case4（3F）＋同页 named-slot case9 的 clone 断言（1F）＋cloneContents html named-slot case（1F）。均为不相交兄弟子树＋端点至少一方在元素内形态。
- 风险：**中高**——R280/R211/R228 是主语料 Range-extractContents/cloneContents/deleteContents 50+ 全绿面的承载件；改拓扑分析必须 A/B 电池 policing，禁 solo 直推批。
- 修形建议：不动 R280 已覆盖路径，新增不相交子树分支（cac 级 scPath/ecPath 定位 → sc 侧 partially-contained 祖先链克隆＋contained 子移入 → ec 侧对称）＋clone 侧镜像。先写探针页钉住三 op × {sc 元素/ec CD、双元素、嵌套深浅} 矩阵再动刀。

## 相邻澄清（不入刀）

- `Range-mutations-normalize.html` 4F 属 Range-mutations 族，非 shadow 机制，另行归簇。
- `crates/dom/src/range.rs`（Rust 侧简化 Range：collect_top_level_nodes 无文本切片/祖先克隆；`attach_shadow_full` 把 ShadowRoot 节点 push 进宿主 `children` 原始列表，封装边界靠查询面过滤）——WPT 面不走此路径（JS shim Range 承载），本轮不动；Rust 侧与 JS 侧职责线留待后续核对（对照 js_dom_bridge.rs Range 桥面）。
- clone_node 深克隆走原始 children（含 ShadowRoot 节点）——若未来 cloneContents 增洞勿在此面误判；本轮失败族不由此引起（B2 实得 frag 为空）。

## 下一步（无冲突队列）

1. 等 k443（作者席 6ef94dc4）落库后，B1（小、独立、低风险）可先行成刀：改 setBaseAndExtent in-doc 门＋探针页（shadow 内 setBaseAndExtent × {open,closed} × 三 op 空转断言 ＋ detachedPara 回归锚）。
2. 簇 A 规范锚已钉定（2026-12-19，见同目录 [SPEC-ANCHOR.md](SPEC-ANCHOR.md)：DOM Standard 无 `dom-range-expand` 锚实证＋`.tentative` 官方标记＋Chromium issue 唯一 help 锚 → 契约＝Chromium 行为，无外部依赖，实现时按该档最小契约直行）。
3. B2 需独立刀窗＋主语料 A/B；探针矩阵先行。
4. event-listener-not-fully-active 6F 按 k439b 既有锚另立 recon。
