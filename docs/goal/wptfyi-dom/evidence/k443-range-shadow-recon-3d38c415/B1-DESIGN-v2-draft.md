# B1 成刀设计（订正版 v2）：setBaseAndExtent in-doc 门 shadow-including root 放宽（seat 3d38c415，2026-12-19）

> **v2 订正（06:3x，作用域分析推翻 v1「实勘订正」）**：v1 称病灶是 else 分支两条 inline
> 上行循环（part06:21319/21321）且「本站点未走 _zwNodeContains」——错误。证据链：
> ① `js_dom_bridge.rs` generate_js_dom_shim：parts 是原单文件字节精确切分，part01.js 首
> 行 `(function() {` 开外层 IIFE，bridge 注释（~8587）「part07 闭合外层 IIFE」⇒ part01–06
> 同一函数作用域；② part03:22654 `function _zwNodeContains` 为 2 空格缩进＝外层 IIFE 顶层
> 声明 ⇒ 提升后 part06 可见；③ part05/part06 多处**无守卫裸调用** `_zwNodeContains` 的
> contains/isConnected 站点在语料中实际工作＝可见性的行为级证明。⇒ part06:21314
> `typeof _zwNodeContains === 'function'` 为真，**活病灶＝helper 分支 21315–21316 两个
> 调用行**（helper 纯 parentNode 上行在 ShadowRoot 断链 → false → 21323 清 ranges）。
> 最初 master.md 侦察条目（「走 _zwNodeContains」）正确；v1 订正系对 typeof 守卫的静态误读
> （evidence 目录无探针 log 佐证）。v1 若按其落点改 else 分支＝改死代码＝**刀静默无效**。

- 前置：k443 落库后成刀（同触 part06.js，hunk 域不相交仍按窗序避让）；根因与修形见同目录 [RECON.md](RECON.md) 簇 B1。
- 病灶（v2 定谳）：`crates/engine/src/js_dom_shim/part06.js:21315–21316`——
  `_zwNodeContains(globalThis.document, anchorNode/focusNode)` 纯 parentNode 上行，shadow
  内节点上行止于 ShadowRoot（spec parentNode=null）永不上达 document → `_inDocF=false` →
  21323 `if (!_inDocA || !_inDocF) { this._ranges = []; … }` 静默清空 → `getRangeAt(0)` 抛
  → tentative 三页外层 test 全红（extract/delete/clone 各 2F）。
  （else 分支 21319/21321 两条 inline 循环是死代码但同缺陷；同刀以同 helper 替换防复活。）

## 修形（一门，三 op 免费成立）

站点本地 shadow-aware 判定 helper（**不改 `_zwNodeContains` 本体**——contains /
compareDocumentPosition / isConnected 语义按 spec 保持纯 parentNode 上行，见 RECON B1）：

```js
// shadow-including 上行判「node 属 document 的 node tree」——遇 ShadowRoot 跳 host
// （shadow 内节点属宿主文档树；ShadowRoot.parentNode=null 不经 host 上行断链）。
// 真 detached（上行到 null 未遇 document）与外文档节点（上行到 foreignDoc）→ false，
// detachedPara/foreignDoc 拒绝面保持。identity 判定走 _zwSameNode（刀95 mask 归一）
// 与活路径语义恒等。先例：part03 _zwCeViewAppendChild 的 (.host!=null)?.host:.parentNode
// 上行（刀123）与 15252/15660 同构。
function _zwSelInDocSh(node) {
  var _c = node, _g = 0;
  while (_c && _g++ < 4096) {
    var _hit = false;
    try { _hit = (typeof _zwSameNode === 'function') ? _zwSameNode(_c, globalThis.document) : (_c === globalThis.document); } catch (_eSD) {}
    if (_hit || _c === globalThis.document) return true;
    var _nx = null;
    try { _nx = (_c.host != null) ? _c.host : _c.parentNode; } catch (_eSD2) { return false; }
    _c = _nx;
  }
  return false;
}
```

落点：21313–21322 整个 try 块替换为 `_inDocA = _zwSelInDocSh(anchorNode); _inDocF =
_zwSelInDocSh(focusNode);`（含 try/catch 语义上收——helper 内自守卫）；21319/21321 死循环
随块替换一并消失（同缺陷，不留复活面）。**其余 Selection 方法（containsNode 21278 /
20885 等）不动**——其 shadow 语义是独立簇，本刀不扩面。

## 探针页（窗后落 corpus，先存设计稿）

页面骨架：`testharness` 三组，全部基于 `<template shadowrootmode>` 声明式 shadow（与语料四页同构）。

- **A 组 · tentative 空转面**（修后须绿，当前 6F 红）：`getSelection().setBaseAndExtent(lightText, o, shadowInnerText, o)` × 三 op（`extractContents`/`deleteContents`/`cloneContents`）× {open, closed}。断言三件套：①不抛（getRangeAt 有 range）②DOM 不动（innerHTML 恒等快照）③frag 为空（`frag.childNodes.length===0` 或字符串化 `""`）。tentative 期望＝shadow 不动、DOM 不动、frag 空（RECON 已论证跨树 cac 空转恰合此期望）。
- **B 组 · detached 回归锚**（门保留面，修前修后都须绿）：真 detached 节点（`document.createElement("p")` 未挂树）作 setBaseAndExtent 端点 → `assert_throws_dom("WrongDocumentError", () => sel.getRangeAt(0))`（与主语料 detachedPara 页同形，防放宽把真 detached 放进来）。补 detached-shadow-host 变体：detached host 的 shadow 内端点同样拒绝（host 上行到 null）。
- **C 组 · 同树正常面**（门不误伤锚）：light DOM 内两点 setBaseAndExtent → 断言 range contents 正常（非空、正确切片）。防「遇 ShadowRoot 跳 host」改动把普通路径写坏。

## 判读与门

- solo ×3 乘数安静窗：A/B/C 三组全绿 + detachedPara 主语料页恒等 + 四页 tentative/非 tentative 基线对账（RECON B2 的 5F 在非 tentative 页，B1 门不得吞其既有 F——GONE-F 期望＝恰 6F）。
- 双臂 A/B 电池：NEW-F=0 硬门；GONE-F ⊆ {四页 tentative 6F}；主语料 Range-extractContents/cloneContents/deleteContents 50+ 全绿面 policing（B1 改的是 Selection 门，Range 三 op 本体不动，但 C 组防误伤仍需电池面复核）。
- 刀面 marker：`_zwSelInDocSh` 符号 A 臂 bin=0 / B 臂≥1（shim 注释域避开他流 k443 撞号字样）。

## 风险

低。单点放宽＋三组探针自锚。注意 `getSelection` 在 closed shadow 宿主页的可见性语义与语料同构即可（语料页自身已验证该路径）。
