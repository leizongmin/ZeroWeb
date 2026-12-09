---
date: 2026-12-09
modules: engine
---

# js_dom_shim get trap 体内 var 状态是死区——函数声明 hoist 即活而赋值不可达

## 问题

刀k263 给元素 proxy 的 get trap 体新增共享快照 store，写成 `var _zwK263Snaps = {}` 与两个 helper 函数并排放在 trap 体尾部（k260/k261 helper 注释块旁边）。首跑探针立刻三面同爆 `Cannot read properties of undefined (reading '#srcN > div:nth-child(1)')`——快照读路径 TypeError，而写路径被 try/catch 静默吞掉（捕获从未落库），失败形与「快照机制完全没生效」无法区分。

## 根因

`_makeProxy` 的元素 proxy 把 22 个 shim part 的代码拼接进 `get: function(_t, prop) { … }` 的函数体内，trap 体本身上万行、按 `prop === '…'` 逐段早返回。放在 trap 体尾部的两类声明命运不同：

- **函数声明**：每次 trap 调用 re-hoist 到函数作用域顶——任何属性查找触发的 trap 调用里 helper 都「存在」。k260/k261 helper 一直工作，正因它们是纯函数声明、函数体只调用更外层作用域的既有函数。
- **`var` 赋值**：赋值语句不 hoist，只在控制流真正到达该行时执行。属性早返回使流永远到不了 trap 体尾部——绑定恒为 hoist 时的 `undefined`。

于是 `_zwK263SnapOf` 里 `_zwK263Snaps[k263key]` 读 undefined 抛 TypeError：serve 路径无包裹直接透传到页面；capture 路径整段 try/catch 把同一 TypeError 吞掉，双向失败且无日志。

## 解决

共享状态不落 trap 体作用域。两个可行位置：

1. **shim 模块作用域**（part05 的 `_zwAttrInstances = new Map()` 形制）——跨 proxy、跨 trap 调用持久，trap 内经闭包链可见；代价是 part04 无模块作用域锚点，逻辑要挪 part05。
2. **`globalThis.__zw*` 命名空间惰性初始化**（k233 `__zwAdoptKeys` 先例）——sel 键控注册表、变更路径写、trap 读的同层兄弟；单文件内改完。

k263 取 2：`_zwK263Store()` 惰性建 `globalThis.__zwK263Snaps`，读路径 store 缺席时安全返 null。

## 判别与避免

- 在 trap 体（或任何「按属性早返回的巨型 dispatch 函数体」）加共享状态时，状态必须放 dispatch 体**外**的作用域；只放函数声明进去是安全的。
- 既有 helper 在同区域工作 ≠ 该区域可以放 var 状态——先例能活是因为声明/赋值的 hoist 差异，不是区域本身可写状态。
- 双向静默失败（serve 抛出＋capture 吞掉同源 TypeError）是这一坑的典型签名：探针报「读值空」而机制看似已接线时，先查 `Cannot read properties of undefined (reading '<键名>')` 形的 serve 报错。
