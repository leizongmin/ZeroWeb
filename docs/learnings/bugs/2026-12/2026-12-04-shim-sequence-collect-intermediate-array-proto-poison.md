---
date: 2026-12-04
modules: zero-engine
---

# shim sequence 收集×中间 JS 数组×毒化原型索引 accessor＝严格模式 TypeError（刀162b holey 案）

## 问题描述

刀162b 给 `CanvasRenderingContext2D.setLineDash` 补 WebIDL #es-sequence 的 @@iterator 协议（sequence-conversion.html 五案翻面）。首版把迭代值收进中间 JS 数组再 `join`，holey 案（页内 `Object.defineProperty(Array.prototype, '1', {get: ...})` + 实参 `[13,,15,16]`）新红 ADDED=1：`Cannot set property 1 of [object Array] which has only a getter`。迭代逻辑本身逐 step 全对（granular step-marker 探针证实），红在与迭代无关的收集载体上。

## 根因分析

`Array.prototype.push` 按规范对新数组当前长度位做 `[[Set]]`：own 属性缺失 → 沿原型链走 → 撞上页内毒化的 `Array.prototype['1']` getter-only accessor → 无 setter + 严格模式 → TypeError。毒化窗口不是 holey 案专属——任何用户可执行代码（页脚本、测试 fixture）都能布该 accessor，所有「新建 JS 数组再逐个写入」的收集形同窗暴露。Chrome 绑定层用 C++ 内部收集值序列，天然不经过 JS 可见数组，故同案绿。

判读陷阱：报错栈锚在 `push` 行，容易误归因「收集逻辑写错」；用分步标记探针（每个迭代 step 后落一个全局标记）即可切割出「迭代正常、写入爆炸」的分层证据。

## 解决方案

收集目标改为不经中间 JS 数组的形态：本例逐值直接拼串（`s += String(+step.value)`，字符串连接不走对象属性写入，天然免疫原型毒化），串即 canvas op 的 host 载体，无额外转换。修复后 holey 案回归基线 Pass（旧 array-join 回退对 WPT 期望恰等值），五案 REMOVED=5 / ADDED=0 闭合。

## 避免方式

shim 内任何「收集用户提供可迭代值」的路径（sequence 转换、构造器 init 迭代、arguments 展开）先问：**写入索引的载体是否是 JS 可见数组？原型索引 accessor 被毒化时 `[[Set]]` 会不会爆炸？** 免疫形：直接拼串/拼接终态载体、数组字面量一次成形（字面量走 CreateDataProperty 不走 `[[Set]]`）、`Object.defineProperty` 写索引（[[DefineOwnProperty]] 不走原型链）。暴露形：`push`/`arr[len] = v` 逐个写入新数组。同族风险面盘点：`URLSearchParams` ctor iterable 分支 `this._p.push(pair)`（当前语料无毒化窗叠加，暂保留；若未来语料出现 proto 毒化+USP 迭代构造同页即触雷，届时按同法硬化）；`_zwCanvasOp` 其他 sequence 形参数路径若有同类收集须同判。
