---
date: 2026-12-21
modules: engine
---

# Symbol.hasInstance 经构造器原型链泄漏到派生用户类

## 问题描述

给 wrapper 接口构造器（per-window interface 域，`_k467fn`）挂自有 `Symbol.hasInstance`
实现「单 realm 近似族判」（o 链含本 wrapper 原型或主原型即 true），修复跨窗
`instanceof` 断言脸。solo 27 页全绿，但 A/B 全量电池抓出 4 个 NEW-F：
`class X extends win.HTMLElement` 派生用户类上的 `element instanceof X` 由假转真，
`assert_false` 断言脸（custom-elements/upgrading.html iframe adoption×2、
parser-uses-registry frame-element owner×1）确定性翻红。

## 根因分析

`instanceof` 的右值方法查找是 `GetMethod(C, @@hasInstance)`，沿**构造器的
`__proto__` 链**走（ECMA-262 InstanceofOperator），不是只看自有属性。派生类
`class X extends P` 的 `X.__proto__ === P`，因此 `x instanceof X` 会解析到父类
P 上的自有 `@@hasInstance` 并以 `this = X` 调用。若该函数忽略 `this`、只用
闭包捕获的原型做族判，主链元素（链含主 HTMLElement.prototype）对一切派生类
误判 true。设计时「CE 用户类 instanceof 不经此径（用户 ctor 无 hasInstance
改写）」的审计只查了自有属性，漏了这条继承径——与 IDL 成员继承、brand check
同属「原型/构造器链上任何一环被改写都会泄漏到派生面」的审计家族。

反方向同样要警惕：族判命中主原型会使 `imported instanceof MyDiv2` 在元素
**未被升级**时也判 true（面罩假绿）——battery GONE-F 中 2 脸实为 importNode
customized-builtin 升级缺口被面罩，守卫修复后回红再显形。

## 解决方案

`@@hasInstance` 函数头加 this 守卫：`this !== _k490Self`（调用方是派生类）时
回落普通语义——walk `o` 的原型链找 `this.prototype`（OrdinaryHasInstance
近似），恢复 spec 行为；`this === _k490Self`（wrapper ctor 本体）才走族判。
验证闭环：solo 27 页（泄漏脸绿＋族D 目标脸保持绿＋预存红逐位保持）→ A/B
全量电池三腿（domparsing＋custom-elements＋dom/nodes）NEW-F=0、GONE-F=4
恰目标闭包、parity 恒等。

## 避免方式

- wrapper/克隆原型设计的预研审计面 = 成员继承＋brand check＋**派生类
  instanceof 继承径**三族缺一不可；solo 页集必须含负语义断言脸
  （`assert_false(x instanceof UserClass)`），20 页正语义集会零警觉。
- 改写构造器自有方法（@@hasInstance/@@species/构造器静态属性）前先问：
  谁会沿 ctor 链继承到它？（`class extends`、`Object.setPrototypeOf(ctor,…)`
  两种径）。函数式补丁须以 `this` 区分「本体调用」与「继承调用」。
- 面罩假绿：加宽判定语义「修好」的脸要核对被测行为是否真发生（如升级/入队
  副作用），否则只是把真缺陷藏进更宽的判定里。
