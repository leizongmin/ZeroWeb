# s10k111 · 刀98：MO 记录 target 页面形归一

**日期** 2026-11-30\
**刀位** 刀94 残量 MutationObserver 族（childList fragment removal 2＋characterData (2) 2）＋PI attribute mutation 1 顺带\
**刀体提交** `c45645b69`（rebase 前本地号；推送后按定锚流程订正。part01 +15/−1（`_mo_notify` 单点归一）＋part06 +18/−5（text/comment/PI 三工厂出口登记））\
**判读二进制** BIN_MD5 `6b71077c02df4282b1c6f67259fe3551`\
**基线锚** 刀97 定锚形（solo F 140 / dom F 158）

## 背景与根因

刀94 工厂出口 mask 形（text/comment/PI/df…）进子列表/页面后，**MO 记录 target 仍是 wrapper/raw 形**：

```
assert_equals: target node must match expected Text node "GED" but got Text node "GED"
```

同渲染异对象——assert_equals 以 `===` 比对（MutationObserver-characterData (2) 2 行、MutationObserver-childList fragment removal 2 行同族）。expected 侧＝注册时刻页面查询捕获的 mask 形（`runMutationTest(n71.lastChild, ...)`）；actual 侧＝记录构造形（part01:9114 解析链：characterData 用调用点自填 `baseRecord.target`＝`_makeProxy` wrapper 形；其余用 `_r188Target` 派生＝wrapper 形）。

## 修形

`_zwPageFace` 注册表（刀96）消费端扩到 MO 记录——**part01 `_mo_notify` 单点归一**：

```js
// characterData：调用点自填 target 按 handle 入口归一
var _k98ct = (handle && typeof _zwPageFaceOf === 'function') ? _zwPageFaceOf(handle) : undefined;
if (_k98ct !== undefined) baseRecord.target = _k98ct;

// childList（R188 派生处）：页面形优先，未登记回落 wrapper 零成本
var _k98face = (handle && typeof _zwPageFaceOf === 'function') ? _zwPageFaceOf(handle) : undefined;
baseRecord._r188Target = _k98face !== undefined ? _k98face : _makeProxy(sel, handle);
```

登记面扩 3 处（part06）：createTextNode/createComment/createProcessingInstruction 工厂出口同 df 刀96 形登记。**刀96「能作父才登记」收窄前提随消费点扩而失效**——新前提＝「能作 MO target 且被 mask 的工厂」，消费端仅 `_mo_notify` 单点非热路径，无 mask 税。

- **预填调用点守卫**：`_r188Target: parentProxy`/`el` 预填（part01:9274/9286）走 `_r188Target === undefined` 守卫不被覆盖，归一面收窄到派生点。
- **消费面审计**：`_r188Target` 唯一读者＝record.target 填充（part01:9114-9119）——归一只影响对外断言面，无内部逻辑依赖 wrapper 身份。
- **意外顺带**：PI attribute mutation 1 行（processing-instruction-attributes）——attributes 记录走同 `_r188Target` 臂，PI 登记后同链闭合。

## 判读（五腿，BIN_MD5 `6b71077c`）

| 腿 | k97 基线 | k98 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等 |
| dom 电池 | 60,237P/158F | 60,007P/153F | **R=5/A=0**（fragment removal 2＋characterData (2) 2＋PI attribute 1 顺带） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0 | 恒等 |

常驻回归＝WPT `dom/nodes/MutationObserver-{childList,characterData}.html`（dom 电池每轮覆盖）。

## 残挂账（下一刀输入）

刀94 残量 dom 余 **3 行**：

1. **childList Node.normalize mutations**——expected[0]＝`n21.lastChild.previousSibling` 注册时刻求值返回 **null**：R3018 兄弟导航（part03:24455，经 `parentNode.childNodes.indexOf(自身)` 动态求值）对子列表里 mask 形 kid 身份 miss（raw self vs mask kid），indexOf −1 → previousSibling null。同域病：part04 R79 handle 元素兄弟导航（`_r79kids[_r79i] === _r79self`）与 document.childNodes 域（3406+）、`_r3kIdx` 域（3436+）——四处 `===`/indexOf 匹配都须刀95 `_zwSameNode` 式归一。
2. **childList Range.insertNode: children insertion mutation**——双 bug：expected[0] 惰性求值 `n91.lastChild.previousSibling`（同 normalize 的 sibling 断链，切片 Text 产物域）＋actual addedNodes[0]＝切片新 Text "E"（记录内容差——切片产物被记入容器 addedNodes，WPT 期望仅 [f91]）。
3. **Text-splitText Split child 1 行**。
