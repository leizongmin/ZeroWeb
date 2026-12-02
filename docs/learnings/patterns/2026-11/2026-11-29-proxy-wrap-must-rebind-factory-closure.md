---
date: 2026-11-29
modules: zero-engine
---

# 工厂闭包捕获变量槽：Proxy 包装必须重指派形

## 问题

刀87 用 `_zwIdlOwnMask(obj)`（Proxy 包装）包装 shim 四工厂（DocumentType×2/Range/TreeWalker·NodeIterator）产物。首版四处都写 `return _zwIdlOwnMask(dt);`（直返），电池 ADDED=13：`doctype.remove()` 无效（`p.childNodes.indexOf(dt)` 找不到自己）、`contains(doctype)`/`isSameNode(doctype)`/`compareDocumentPosition(doctype)` 自比较恒 false。

## 根因

对象字面量方法闭包捕获的是**外层变量槽**，不是对象值。工厂 `return proxy` 后：闭包里的 `dt` 仍是裸对象，而树/页面持有的是 proxy——`childNodes` 数组存 proxy、`indexOf(裸dt)` 恒 -1；`other === dt`（other=proxy，dt=裸）恒 false。同一逻辑对象存在两个身份（裸 vs proxy），所有身份敏感路径（自比较、容器查找、WeakMap 键、注册表去重）分裂。

## 方案

包装必须重指派：`dt = _zwIdlOwnMask(dt); return dt;`。JS 闭包运行时读变量槽当前值，重指后全部既有闭包读到 proxy，身份归一。修正后电池 ADDED 13→6（余 6 行是 assert_readonly 查 own descriptor 的另一本质残面，见接口原型挂载真重构位）。

## 适用边界

- 工厂内 `var x = {...}; x = wrap(x); return x;`——字面量方法体引用 `x` 的都在延迟运行时读，重指生效；字面量**求值期间**就引用 `x` 本体的（IIFE 立即执行）不受重指影响，需单独核。
- 注册表如果 push 的是裸对象引用，同样要在重指**之后** push（push 时读到的是已重指的槽值）。
- 判断「包装安全」时逐点区分：闭包捕获变量（重指救得了）vs 数据结构已存裸引用（必须在存储前重指）。
