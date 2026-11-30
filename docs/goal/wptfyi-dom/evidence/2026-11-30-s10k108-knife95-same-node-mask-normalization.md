# s10k108 · 刀95：`_zwSameNode` mask 配对归一

**日期** 2026-11-30\
**刀位** 刀94 次生面第一族收编——Node 身份判定原语的 mask 感知\
**刀体提交** `f0a40e11b`（rebase 后定锚；rebase 前本地号 `027e4b9ee`，patch-id `b386468e21a2` 重放保真。part03 +15/−1，`_zwSameNode` 单点。rebase 并入上游 06 css 流 k182 `b2b3bed4a`——part03 @18383 +12/−5 与本刀 @16195 hunk 不相交；HEAD 复验 bin `93c7abb7e8fbff3773b421f7b8b2ffd1` solo 140F 与 k95 恒等 R=0/A=0，REMOVED=185/ADDED=0 不动）\
**判读二进制** BIN_MD5 `d7af539e57310131a8dac602ddbd9ab5`\
**基线锚** 刀94 定锚形（v6，solo F 140 / dom F 177）

## 背景与根因

刀94 残量 27 行五族之一（第一族 9 行）：`detachedTextNode.contains(detachedTextNode)` 自含族。根因＝工厂出口 mask proxy 每次 `_zwIdlOwnMask` 产**新 Proxy**（无 sel 域的 `_proxyCache` 等价物），工厂 own 方法字面量闭包捕裸 target（part06 `contains: function (other) { return _zwNodeContains(dt, other); }` 形），页面传入 proxy arg——`_zwNodeContains` 沿 parent 链的 `_zwSameNode(cur, ref)` 纯 `===` 判定跨形失配。detached 节点无父，唯一 true 路径即自含 identity。

## 修形

`_zwSameNode`（part03:16197）加双向 `_zwMaskRawOf` 归一：

```js
if (a === b) return true;
var _snRawA = _zwMaskRawOf(a);
var _snRawB = _zwMaskRawOf(b);
if (_snRawA === undefined && _snRawB === undefined) return false;
var _snA = _snRawA !== undefined ? _snRawA : a;
var _snB = _snRawB !== undefined ? _snRawB : b;
return _snA === _snB;
```

- **首版单侧短路证伪**：`rawOf` 仅对 proxy 有值（WeakMap proxy→raw），裸对象侧恒 undefined——首版 `if (rawOf(a)===undefined) return false` 漏「裸 ref ↔ proxy arg」方向（cDP own 入口 `_zwCompareDocumentPosition(dt, other)`），contains 翻绿而 cDP 3 行未翻；双侧各自归一后比较翻绿。
- 零成本快道：`_zwIdlMaskRev` 未初始化时（part03 顶层先于 part06 eval）`_zwMaskRawOf` 恒 undefined。
- 影响面：`_zwNodeContains`/`_zwCompareDocumentPosition`/`_zwIsEqualNode` 全部共用此原语；语义方向＝「proxy 与其裸对象是同一节点」（spec 语义正确）。

## 判读（五腿，BIN_MD5 `d7af539e`）

| 腿 | v6 基线 | k95 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等（REMOVED=185/ADDED=0 不动） |
| dom 电池 | 60,346P/177F | 60,404P/171F | **R=6/A=0**（contains 3＋cDP 3 翻绿，零新红） |
| TT | 14F | 15F | +1 行系上游刀95 innerText setter 归因（s10k107 已落账），非本刀机制 |
| SAN | 5F | 5F | 恒等 |
| reftest | exit 0 | exit 0 | 恒等 |

## 假绿教训重犯警告

第一版修丁后单页跑 `Node-getRootNode` grep Fail 空＝误判绿；电池腿（双向修丁 bin）同页红。grep 空≠绿——判读必须 Pass/Fail 计数双向核对（slice-run-zero-pass-lines 先例重犯边缘，本刀在电池判读中纠正）。

## 残挂账（下一刀输入）

1. **parentElement docfrag 2 行＋getRootNode fragment 1 行**（同一根因）：R84 反链（part04:9314 `_r84Parent = _makeProxy(null, handle)`）与 handle 子臂 parentNode getter 返回**缓存 wrapper proxy**，页面持 mask proxy——`assert_equals(el.parentNode, frag)` 身份分裂。R84 plain 子臂记 `this` 形（调用形保真）已绿（rootNode 页其余行过），handle 子臂走缓存形。候选修：handle 子臂 R84 同款 this 形 defineProperty（需先探针定 wrapper trap 的 expando/target 层序与 `_parentNodeFor` 消费优先级）；注册表方案（工厂出口登记 handle→页面形）有全树热路径 mask 税风险（qSA 先例）否决。
2. df mask 撤除方案量化否决：df 相关 REMOVED 仅 8 行（too-few-args 7＋stringification 1），撤 mask 换 parentElement 2 行净 −6。
3. 上游刀95 TT 1 行（`SVGScriptElement.innerText` sink 块赋值）跨流协调仍挂（s10k107 落账）。
4. 刀94 残量余族：HierarchyRequestError 7＋childList Range mutations 5＋characterData (2) 2＋commonAncestorContainer 3＋Split child 1＋PI 1。
