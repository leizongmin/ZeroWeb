# B1 成刀设计：setBaseAndExtent in-doc 门 shadow-including root 放宽（seat 3d38c415，2026-12-19）

- 前置：k443 落库后成刀（同触 part06.js，hunk 域不相交仍按窗序避让）；根因与修形见同目录 [RECON.md](RECON.md) 簇 B1。
- **病灶（v2 订正 2026-12-19 06:3x，seat 3d38c415——v1「实勘订正」被作用域分析推翻）**：v1 称病灶＝else 分支两条 inline 上行循环（21319/21321）且「本站点未走 `_zwNodeContains`」——错误，系对 part06:21314 `typeof _zwNodeContains === 'function'` 守卫的静态误读。作用域证据链：①part01.js 首行 `(function() {` 开外层 IIFE、js_dom_bridge.rs（~8587）注释「part07 闭合外层 IIFE」⇒ part01–06 同一函数作用域；②part03:22654 `function _zwNodeContains` 2 空格缩进＝IIFE 顶层声明，提升后 part06 可见；③part05/part06 多处无守卫裸调用实际工作＝行为级证明。⇒ 守卫恒真，**活病灶＝helper 分支 21315–21316 两个 `_zwNodeContains(globalThis.document, …)` 调用**（helper 纯 parentNode 上行在 ShadowRoot 断链 → `_inDocF=false` → 21323 清 ranges）。按 v1 落点只改 else 分支＝改死代码＝刀静默无效。原 master.md 侦察条目「走 _zwNodeContains」正确；else 分支 21319/21321 是同缺陷死代码，同刀以同 helper 替换防复活。

## 修形（一门，三 op 免费成立）

两条上行循环改 **shadow-including root 同树**判定：遇 ShadowRoot 跳其 host 继续（对齐 spec「node 属 document 的 node tree」语义；ShadowRoot 节点物理存在于宿主 children，上行链可达 host）；上行到根仍无 document → 真 detached，拒绝面保留。落点只动这两条循环（或引入同构 helper 仅此站点替换）；禁止改 `_zwNodeContains` 本体或其余上行循环调用点（语义各异）。

## 探针页（窗后落 corpus，先存设计稿）

页面骨架：`testharness` 三组，全部基于 `<template shadowrootmode>` 声明式 shadow（与语料四页同构）。

- **A 组 · tentative 空转面**（修后须绿，当前 6F 红）：`getSelection().setBaseAndExtent(lightText, o, shadowInnerText, o)` × 三 op（`extractContents`/`deleteContents`/`cloneContents`）× {open, closed}。断言三件套：①不抛（getRangeAt 有 range）②DOM 不动（innerHTML 恒等快照）③frag 为空（`frag.childNodes.length===0` 或字符串化 `""`）。tentative 期望＝shadow 不动、DOM 不动、frag 空（RECON 已论证跨树 cac 空转恰合此期望）。
- **B 组 · detached 回归锚**（门保留面，修前修后都须绿）：真 detached 节点（`document.createElement("p")` 未挂树）作 setBaseAndExtent 端点 → `assert_throws_dom("WrongDocumentError", () => sel.getRangeAt(0))`（与主语料 detachedPara 页同形，防放宽把真 detached 放进来）。
- **C 组 · 同树正常面**（门不误伤锚）：light DOM 内两点 setBaseAndExtent → 断言 range contents 正常（非空、正确切片）。防「遇 ShadowRoot 跳 host」改动把普通路径写坏。

## 判读与门

- solo ×3 乘数安静窗：A/B/C 三组全绿 + detachedPara 主语料页恒等 + 四页 tentative/非 tentative 基线对账（RECON B2 的 5F 在非 tentative 页，B1 门不得吞其既有 F——GONE-F 期望＝恰 6F）。
- 双臂 A/B 电池：NEW-F=0 硬门；GONE-F ⊆ {四页 tentative 6F}；主语料 Range-extractContents/cloneContents/deleteContents 50+ 全绿面 policing（B1 改的是 Selection 门，Range 三 op 本体不动，但 C 组防误伤仍需电池面复核）。

## 风险

低。单点放宽＋三组探针自锚。注意 `getSelection` 在 closed shadow 宿主页的可见性语义与语料同构即可（语料页自身已验证该路径）。
