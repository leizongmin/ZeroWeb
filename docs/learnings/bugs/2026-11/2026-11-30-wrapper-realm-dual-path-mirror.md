---
date: 2026-11-30
modules: engine
---

# wrapper 替换导出函数身份时 realm 归属必须双路镜像——属性印记＋Map 登记是独立世界

## 问题

刀107'v 给 iframe realm 导出函数加 wrapper 包装（`fn.apply` 转发＋调用期执行窗烙章）后，
Event-dispatch-throwing-multiple-globals 案1 回归：iframe 内**函数** listener 抛错 →
`errorEvent.target` 实得 null（期望＝iframe window）。探针显示 wrapper 已透传属性印记
（brandIsW=true），target 仍 null——只修属性一路不完整。

## 根因分析

realm 归属有两路消费方，读取方式不同：

1. part03 事件派发循环按 fn **属性**读 `_zwRealmWin`（对象 listener 也走此路）；
2. part05 `EventTarget.prototype.dispatchEvent` 独立派发循环对**函数** listener 只走
   `__zwRealmOf` Map 按 fn **身份**反查（旧码 21227 区对函数不读属性，一直由 Map 补位）。

wrapper 换身份后 Map 反查 miss → `report(err, null)` → 主窗 fallback
（`_dispatchToListeners` 直调不设 target）。首版修复只镜像属性印记，函数 listener 路仍断。

## 解决方案

两处 wrapper 工厂（part01 names206 合并 Function 通道、part05 defer 通道）对原函数的
realm 归属做**双路镜像**：

```js
// 属性印记：undefined 不覆盖，防抹掉 wrapper 自身默认
try { if (fn._zwRealmWin !== undefined) wrapped._zwRealmWin = fn._zwRealmWin; } catch (e) {}
// Map 身份登记：has(fn) 才登记，防给无关函数建档
try {
  if (globalThis.__zwRealmOf && globalThis.__zwRealmOf.has(fn)) {
    globalThis.__zwRealmOf.set(wrapped, globalThis.__zwRealmOf.get(fn));
  }
} catch (e) {}
```

## 如何避免

shim 内任何「替换/再包装函数身份」的改动，必须审计全部「按函数身份查 realm 归属」的
登记点与消费点：属性槽与 Map 身份登记是两套独立体系，只镜像一路必断另一路。新增
wrapper 前先 grep 两类消费面（属性读点＋`__zwRealmOf.get` 点），逐一对镜像。
判读上：探针断言「属性透传生效」不等于「所有消费路恢复」——回归页须按真实消费路径
（本例：函数 listener + dispatchEvent）端到端验证。
