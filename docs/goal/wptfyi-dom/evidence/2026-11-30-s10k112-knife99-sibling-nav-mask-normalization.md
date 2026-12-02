# s10k112 · 刀99：兄弟导航 mask 形归一

**日期** 2026-11-30\
**刀位** 刀94 残量 MutationObserver normalize／Range.insertNode childList 2 行\
**刀体提交** `e9b4d9da4`（rebase 后定锚；rebase 前本地号 `160ad5664`，patch-id `fc56b561683070af37498f070bf50b3d10a8abcc` 重放保真。part03 +36/−4（R3018 共享 getter 双向归一）＋part04 +16（R79 归一臂）＋part06 +10（textEl 接线）。rebase 并入上游 html-semantics 流 s865 `363f263c8`——docs 域（html-semantics-compat.md）与本刀 part03/04/06 文件域零相交且 docs 不进二进制，HEAD 码域与判读 bin 恒同，复验自动闭合）\
**判读二进制** BIN_MD5 `f3093c7889fd608981e4d9c2bd36ed52`（k99v2）\
**基线锚** 刀98 定锚形（solo F 140 / dom F 153）

## 背景与根因（两轮探针定谳链）

normalize 行 expected[0]＝`n21.lastChild.previousSibling`（注册时**立即求值**）落 **null**。k99diag 探针逐层证伪：

1. **第一轮**：R3018 共享 getter 归一（kid 侧）＋R79 归一臂（kid 侧）——未翻。探针：`ps=null`、`kid1PS=null`、`pnIsN21=true`（parentNode 域正常非断点）、`data=GED`＋`lcIsLast=true`（lastChild 身份正确，`[object HTMLDivElement]` 为 mask 形渲染假象）。
2. **第二轮**：textEl 本地视图接线（part06 `_zwRegisterTextEl` own `previousSibling: null` 字面量字段换 R3018 getter）——未翻。探针链证明真执行点不在 textEl 域（工厂 createTextNode 产物走 handle 域）。
3. **定谳**：真链＝mask GED → mask trap `t[p]`（t＝`_wrapHandle(handle)`＝**wrapper proxy**）→ **wrapper trap R79 分支是唯一执行点**。R79 归一臂首版 `_k99r79s = _zwMaskRawOf(_r79self)`——self 是 wrapper 形，rawOf(wrapper)＝**undefined**（WeakMap 只记 mask→raw）→ 整臂死。mask kid 的 rawOf＝其 wrapper 形——`rawOf(maskGED) === wrapperGED`（self 回落原形后直命中）。
4. **终版**：两侧各自归一、undefined 回落原值（刀95 `_zwSameNode` 双向归一同构）——探针翻面 `ps=AN`＋`kid1PS=CH`。

## 修形（三域）

1. **part03 R3018 共享 getter**（previousSibling/nextSibling）：快道 `indexOf` 不变，miss 后归一循环——self 侧 `rawOf(node)` undefined 时回落 node 本体，kid 侧同构回落后 `===` 比较。
2. **part04 R79 handle 域**：self rawOf 提到循环外（每 kid 不重算）＋undefined 回落原形；kid 侧 rawOf miss 回落 kid 原值。
3. **part06 textEl 本地视图**：`_zwRegisterTextEl` node 的 own `previousSibling: null`/`nextSibling: null` 字面量字段（静态永不随插入/移动更新——同款病独立面）换 R3018 共享 getter 接线（`.previousSibling =` 直写面已审计为零）。

## 判读（五腿，BIN_MD5 `f3093c78`）

| 腿 | k98 基线 | k99 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等 |
| dom 电池 | 60,007P/153F | 60,047P/151F | **R=2/A=0**（normalize＋Range.insertNode children insertion——后者切片 Text 误记内容差顺带闭合） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0 | 恒等 |

单页实证：MutationObserver-childList 38P/0F。探针页 `zz-k99diag-probe.html` 判读后已删。

## 残挂账（下一刀输入）

刀94 残量 dom 余 **1 行**：Text-splitText「Split child」。
