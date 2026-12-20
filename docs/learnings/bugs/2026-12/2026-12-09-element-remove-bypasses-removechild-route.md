---
date: 2026-12-09
modules: engine/js-dom-shim
---

# el.remove() 不经 parentNode.removeChild——DOM 移除面补偿须双站点

## 问题描述

刀k260 给「摘挂 sel 章元素」的窗口补偿（attr 快照）只在 `removeChild` 的 R125 摘挂臂落码后，真实页 popover-focus.html 的 `popover.remove()` 路由完全没被覆盖：探针页同形 `document.body.removeChild(e)` 补偿命中，`e.remove()` 补偿不命中（插桩 reach 计数前者 +1 后者不动）。

## 根因分析

元素 proxy 有两条独立移除实现：`prop === 'removeChild'`（父 proxy 上的方法体，内含 R125 摘挂臂）和元素自身 `prop === 'remove'`（`el.remove()` 直达，sel 形分支直接 `__zw_remove(sel) + _zwMarkRemoved`，part04）。原型链 `Node.prototype.remove`／k88 ops 模板最终都转发回 proxy 的 `remove` 键，`removeChild` 体不会执行。两条路由的发射语义不同：`remove()` 无 `__zwLastRemoveWireSel` stamp（R334 配对消费链因此只覆盖 removeChild 摘挂形）。

## 解决方案

补偿逻辑抽共享 helper（`_zwK260SnapshotAttrsBeforeRemove`），在两处发射点各调一次：removeChild R125 臂 wire 发射行前＋`remove` sel 分支 `__zw_remove(sel)` 前。判别手段：补偿块入口 `globalThis` 计数器插桩＋页面 dump（探针 d 形），比静态推断快且不误判。

## 避免方式

给「元素移除」面加补偿或改发射序时，先枚举全部移除路由（removeChild／remove／replaceWith／Text.remove 等各自实现），逐站点核对；只修一处时用插桩计数验证另一路由确实不经过它，而不是假设转发收敛。
