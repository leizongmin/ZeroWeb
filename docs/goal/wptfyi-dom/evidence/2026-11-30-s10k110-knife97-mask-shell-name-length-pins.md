# s10k110 · 刀97：工厂 mask 壳 name/length 双钉

**日期** 2026-11-30\
**刀位** 刀94 残量第一族末面——HierarchyRequestError appendChild 挂账 7 行（实为 insertBefore 断言族）\
**刀体提交** `8491bed98`（rebase 前本地号；推送后按定锚流程订正。part06 +9 单文件）\
**判读二进制** BIN_MD5 `cc0c5051e6b3e4cee5722efdeec04b14`\
**基线锚** 刀96 定锚形（solo F 140 / dom F 165）

## 背景与根因

挂账「HierarchyRequestError appendChild 7 行」全在单页 `dom/nodes/Node-insertBefore.html`（pre-insertion-validation-hierarchy.js 共享 helper）。失败详情＝**arity TypeError 挡门**而非校验缺失：

```
assert_throws_dom: function "() => insert(doc, doc.createTextNode("text"))" threw object
"TypeError: Failed to execute 'insertBefore': 2 arguments required, but only 1 present"
that is not a DOMException HierarchyRequestError: property "code" is equal to undefined, expected 3
```

helper 源码（pre-insertion-validation-hierarchy.js）：

```js
function insert(parent, node) {
  if (parent[methodName].length > 1) {
    parent[methodName](node, null);   // insertBefore 形
  } else {
    parent[methodName](node);          // append/prepend 形
  }
}
```

WPT 以 `length` 分支调用形。根因＝刀94 `_zwIdlOwnMask` get trap 的 arity 门壳（part06:26190）**漏钉 length**——刀93 壳（part16:1246-1247）有 `defineProperty(fn, 'name'/'length')` 同款而此处缺失，壳函数字面量无形参 → `length=0` → helper 误入单参分支 → 被壳自身 arity 门拒。七条 HierarchyRequestError 校验（R296 step-6：Text→doc、element+hasEl、doctype+hasDt、doctype 位置约束双向、fragment 双元素族＋R376 Attr）shim 早已在位，从未被走到。

## 修形

part06 壳补双钉（`_k94Gated` 按 raw fn 缓存，一次生效幂等）：

```js
w._zwK93Arity = req;
try { Object.defineProperty(w, 'name', { value: nm, configurable: true }); } catch (_e97n) {}
try { Object.defineProperty(w, 'length', { value: req, configurable: true }); } catch (_e97l) {}
```

WebIDL：operation 的 length＝必选参数个数（https://webidl.spec.whatwg.org/#es-operation）。

- **暴露面唯一性**：append/prepend/replaceChildren req=1 族与 `length > 1` 判定无关（length=0 ≤ 1 同走单参分支）故未暴露；replaceChild 页不用此 helper——insertBefore（req=2）是唯一依赖 `length > 1` 分支的面。
- 消息形差异（本壳无 `on 'iface'` 后缀）不在本刀域：断言只查 DOMException code=3，双参后走不到 arity 门。

## 判读（五腿，BIN_MD5 `cc0c5051`）

| 腿 | k96 基线 | k97 | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2529P/140F | R=0/A=0 恒等 |
| dom 电池 | 60,404P/165F | 60,237P/158F | **R=7/A=0**（insertBefore 断言族 7 行全翻绿；P 差 −167＝巨页截断落位噪声，F 集零差排除——dom-leg-perfile 判读口径） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0 | 恒等 |

常驻回归＝WPT `dom/nodes/Node-insertBefore.html` 内嵌 pre-insertion-validation-hierarchy 族（dom 电池每轮覆盖，与修复同面）。

## 残挂账（下一刀输入）

刀94 残量 dom 余 **8 行**：

1. **childList Range mutations 4 行**（MutationObserver-childList：Node.normalize／insertBefore/appendChild fragment removal／Range.insertNode children insertion）——R262 childList 调整器域，下一刀首选。
2. **characterData (2) 2 行**（Range.deleteContents／extractContents child and data removal）——同族 Range 面。
3. Split child 1（Text-splitText）＋PI attribute mutation 1（processing-instruction-attributes）。
4. 上游刀95 TT 1 行跨流协调仍挂。
