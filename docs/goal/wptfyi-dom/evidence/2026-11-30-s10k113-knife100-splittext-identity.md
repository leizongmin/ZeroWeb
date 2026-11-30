# s10k113 · 刀100：Text.splitText 切片身份归一

**日期** 2026-11-30\
**刀位** 刀94 残量最后一行——Text-splitText「Split child」\
**刀体提交** `b0c3cd54c`（push 时 pull --rebase 并入上游 html-semantics 流刀101 `7c4dbd01b`——part03/05 shadow own textContent/nodeValue 遮蔽刀，与本刀 part04 文件域零相交但 shim js 内嵌使 bin 变：rebase 前本地号 `f462abba1`、patch-id `c41f430039dd9631f441f1ad3f4e5e2b83272ef7` 重放保真。HEAD 复验重建 bin `f35953920db6be652c7afc1ba21d581e`：Text-splitText 6P/0F＋MutationObserver-childList 38P/0F 双页 EXIT=0 恒等＝刀99/100 判读域零扰动自动闭合）\
**判读二进制** BIN_MD5 `e6c23399819f581c5ae1de70d6c49e30`（k100v1，rebase 前码域）\
**基线锚** 刀99 定锚形（solo F 140 / dom F 151）

## 背景与根因（k100diag 探针九判据定谳）

失败签名 `expected Text node "eu" but got Text node "eu"`——两侧 data 渲染恒等、真身两对象。
断言链定位：`assert_equals(text.nextSibling, new_text)`（同一物性断言）。

k100diag 探针（SENTINEL 必 Fail 形，每判据独立 test）：

1. `c2nsNT=false`：`text.nextSibling === new_text` miss——病面确认
2. `c3cnNT=false`：`parent.childNodes[1] === new_text` miss
3. `c6nsCN=true`：`text.nextSibling === parent.childNodes[1]` 命中——**列表内读侧身份稳定**（R79 快道），分裂只在「插入形 vs 返回形」
4. c1 len=2 / c4 c5 data "eu" / c7 c8 parentNode 挂对 / c9 nodeType 3——全正常

**定谳**：part04 splitText（R196）`nt = createTextNode(tail)`（工厂出口 mask 形，刀98），
但 `_r196Wrap = _wrapHandle(nt.__zwHandle)` **新建另一个 wrapper proxy** 插入
`_handleChildren` 列表、`return nt` 返回 mask 形 → splitText 返回值 ≠ 列表元素。
appendChild 域惯例 = `_recordHandleChild` 原样存调用者传入形（R315 identity 归一先例：
「页面视角 identity 优先」——重挂翻转缓存以页面持有的形 A 为准）——splitText 的
`_wrapHandle` 新建是不一致特例。

## 修形（单点）

part04 splitText 插入面：`_r196Wrap` 消除，splice/push/`addedNodes` 全用 `nt` 本身。
spec concept-text-split：返回节点即插入节点。R79/R3018 归一臂对 mask 元素天然穿透
（rawOf(mask)=wrapper，self=wrapper 直命中——刀99 修形顺承）。

## 判读（五腿，BIN_MD5 `e6c23399`）

| 腿 | k99 基线 | k100 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等 |
| dom 电池 | 60,047P/151F | 60,067P/150F | **R=1/A=0**（Split child 唯一移除；ΔP+20 为巨页截断落位噪声，F 集配方零差排除） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0（Text 204/204） | 恒等 |

单页实证：Text-splitText 5P/1F → **6P/0F**（EXIT=0）。探针复跑 c2/c3 翻 true；
探针页判读后已删。

## 残挂账

刀94 残量 dom 清零（本刀后）。上游刀95 TT 1 行（`SVGScriptElement.innerText`
sink 块赋值）跨流协调仍挂。
