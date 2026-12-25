---
date: 2026-12-24
modules: engine, wpt-runner
---

# WPT 反射属性语料的 `in` 注册门前置守卫——skip 不产结果，两侧总数可不同

## 模式

shadow-dom/reference-target 的 property-reflection 三页（getter/idl-setters/imperative-setup）与同族 helper 页用一个前置守卫决定测试是否存在：

```js
function test_property_reflection(..., attribute, reflected_property, ...) {
  // There's nothing to test if the referencing element type doesn't have the reflecting property.
  if (!(reflected_property in document.createElement(referencing_element_type))) {
    return;   // 在 test() 注册之前——skip 案不进结果集
  }
  test(function () { ... }, `...`);
}
```

主矩阵 16 属性 × 15×15 元素组合共 3600 次调用，chrome @pin 只报 1846/1845/1845 条——差额就是 chrome 侧被 `in` 真值挡在注册门外的组合。

## 判读要点

1. **两侧总数不可比≠实现有缺**：先核对 helper 有没有前置守卫、守卫读的是不是实现差异面（这里是「接口是否含该反射属性」）。守卫存在的语料里，结果集大小本身就是接口面的函数。
2. **FAIL vs SKIP 是两种收口**：我方 `in`=true（泄漏）→ 案进跑 → getter 未实现 → FAIL；对齐 chrome 真值（`in`=false）→ 案 skip → FAIL 消失但**不产 Pass**。对账时这批键走 `Fail→None`（消失），不走 F2P；键级 diff 要按「消失键全属目标属性、零误伤、零新增」验证外科性（刀k542：405 键恰全 interestfor、9 tag×45）。
3. **语料互斥用 chrome 定真值**：同一语料树里既有钉「无此反射」的页（interestfor-input-invalid：`assert_false('interestForElement' in input)`），又有矩阵跑「有此反射」组合的页——chrome 两页同时绿的唯一解释就是 skip 守卫。此时按「chrome 缺此反射 ⇒ 我方也须缺」收口；若扩面使矩阵案转 Pass，钉无页必反红。
4. **runner 侧结构性排除先于归因**：idlharness.* 页被 testharness_console.rs 名单排除（WebIDLParser 依赖），其 chrome 结果（如 c=[44,44]）在我方管线不存在对应面，不算缺口也不算回归。

## 适用范围

任何「helper 门前置 `in`/feature-detect」形态的语料（property-reflection 族、idlharness 生成页、feature-gated interface 测试）在对账、修失败面、扩面前都先做此勘形，避免把「chrome skip 的案」当成可收的 F2P 面，或把泄漏型 `in` 跑出的 FAIL 误判为功能缺口。
