---
date: 2026-11-29
modules: zero-engine
---

# JS 查找表对象必须用 Object.create(null)

## 问题

刀87（wptfyi-dom IDL own 遮蔽伪装）的 `_zwIdlOwnMask` 用普通 `{}` 做 mask 白名单表，trap 里 `if (masked[p]) return undefined` 判键。实测 `walker.hasOwnProperty('toString')` 返回 false（mask 误生效），而 `String(tw)` 仍输出 `[object TreeWalker]`（get 走 target own branding）——同一属性「hasOwnProperty false 但行为是 own」自相矛盾。

## 根因

`masked['toString']` 不是 own 查找而是普通 get：沿原型链命中 `Object.prototype.toString`（函数，真值）。同理 `valueOf`、`constructor`、`hasOwnProperty`、`isPrototypeOf`、`propertyIsEnumerable`、`toLocaleString`、`__proto__` 等 Object.prototype 全部成员名都会让空表返回真值——掩码/白名单表对所有这些键名恒误判「在表中」。

## 方案

查找表一律 `Object.create(null)`（无原型对象），读键退化为纯 own 查。修复后 `hasOwnProperty('toString')` true（toString 保留 own）、其余公开名 mask 正常。凡是「键名集合来自 getOwnPropertyNames、用 get 语义查表」的场景（掩码表、白名单、去重集、计数器）同适用；用 `Map` 亦可。

## 判读侧提示

该 bug 的探针特征就是「两个读路径不一致」：get 沿 target/原型链正常、hasOwnProperty/getOwnPropertyDescriptor 走 trap 异常。遇到 Proxy trap + 表驱动逻辑的对象行为分裂，先检查表的原型。
