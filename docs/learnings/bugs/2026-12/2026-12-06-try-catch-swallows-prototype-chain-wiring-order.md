---
date: 2026-12-06
modules: engine
---

# try/catch 吞接口链挂 throw＝原型链静默缺，钉测 instanceof 才暴露

## 问题描述

刀k309 给 shim 补 CSSGroupingRule/CSSConditionRule 接口链时，链挂行 `Object.setPrototypeOf(globalThis.CSSSupportsRule.prototype, ...)` 写在 CSSSupportsRule 空壳定义**之前**（同区另一既有 k146 块在数十行之后才定义该全局）。执行到链挂行时 `globalThis.CSSSupportsRule` 是 undefined，`.prototype` 属性访问 throw TypeError，被包裹链挂的 `try { ... } catch (_e) {}` 吞掉——语法检查、运行时扫描、其余接口链全部正常，唯独 CSSSupportsRule.prototype 的原型链根本没设置。`@supports` 规则物化对象 `instanceof CSSGroupingRule` 恒 false，仅常驻钉测的 instanceof 断言抓出。

## 根因分析

- shim 惯用 `try { ... } catch (_eXx) {}` 包裹防御性接线（接口可能未建模，缺席时静默跳过是**有意设计**）——但这也把「接线时机早于依赖定义」这类真实 bug 静默化为无操作。
- 失败无任何信号：bin 构建、语法门、其余钉测全绿；`catch` 参数命名（`_eG9d`）不产生日志。
- 同文件内同接口的定义与链挂分离数十行（分属不同刀的注释块），顺序倒置在 review 时不易察觉。

## 解决方案与避免方式

1. **接线位置纪律**：`Object.setPrototypeOf(X.prototype, ...)` 必须放在 X 全局空壳定义（`if (typeof globalThis.X !== 'function') { globalThis.X = function ... }`）**之后**紧邻处，不与同链其他接口的接线合并成块。
2. **钉测断言全链**：给接口链建模时，常驻钉测对**每一个**接口物化对象断言 `instanceof <祖先>`（只断言叶子接口自身 instanceof 不够——本例 @media 链通、@supports 链断，两臂都有钉测才定位到顺序坑）。
3. **语法门后加链存在性 grep**：`node --check` 只验语法；链挂行计数（如 `grep -c "setPrototypeOf(globalThis.CSSSupportsRule.prototype"`) 为 0 或位置早于定义块时手工复核。
4. 排查形：`instanceof` 为 false 而 `typeof 全局 === 'function'` 为 true 时，先核 prototype 链挂行的执行时序（定义先后），再查物化点用的 prototype 对象是否同一引用。
