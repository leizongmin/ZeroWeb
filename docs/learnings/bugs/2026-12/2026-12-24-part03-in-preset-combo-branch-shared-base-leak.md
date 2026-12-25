---
date: 2026-12-24
modules: engine
---

# part03 `in` 预置组合分支共享 base 名单——收窄默认门必须同步收窄 concat 链

## 问题

shadow-dom/reference-target property-reflection 三页各 135F（405F）：`input`/`output`/`select`/`textarea`/`object`/`label`/`fieldset`/`legend`/`option` 九类元素的 `interestForElement` 反射案全跑全败；interestfor-input-invalid.tentative.html 的 `assert_false('interestForElement' in input)` 三脸红。而 chrome @pin 两页同时全绿——两语料对「input 是否有此反射」互相矛盾。

## 根因

part03 `_makeProxy` 的 `in` 预置（proxy target own-key defineProperty，页面脚本 `in` 不调 has trap 走 target 键面）按 tag 分支选组合名单：

```js
var _zwInNamesCbi = _zwInNamesBase.concat(['interestForElement']);
var _zwInNamesLabel = _zwInNamesCbi.concat(['htmlFor', 'control', 'form']);
var _zwInNamesForm = _zwInNamesCbi.concat(['form']);   // k469 form 族分支同用此
```

刀k208 把 interestForElement 的 `in` 门收窄到 A/AREA/BUTTON/MENUITEM 时**只改了默认分支的赋值**，五个组合分支（LABEL/TEMPLATE/OUTPUT/LEGEND/OPTION 与 k469 form 族）仍以含 interestForElement 的 `_zwInNamesCbi` 为底 concat——11 个 tag 的 `in` 继续泄 true。共享 base 名单的 concat 链是收窄动作的盲区。

## 解决与避免

- 修复（刀k542）：五组合底 Cbi→Base（只去 interestForElement，其余成员维持原口径）；BUTTON 需要 interestForElement＋form 两员，单独 `_zwInNamesCbiForm` 门供面，k469 臂撤出 BUTTON——注意 else-if 链中 BUTTON 原本被 k469 分支覆写 Cbi 门赋值，撤出后供面责任移交新门，净面恒等。
- 避免方式：收窄某个按 tag 分支选择的预置属性时，grep 该属性名在名单定义区的**全部 concat 消费点**（`grep -n '<属性>' part*.js` 应只命中目标分支），任何一个组合分支以含此属性的名单为底都会重新泄漏。同名名单被多个分支共享时，改「谁在用」比改「名单内容」更安全。

## 语料冲突的判读

两页 chrome 同时绿的矛盾（property-reflection 需要 input 有此反射 vs input-invalid 钉无）靠 helper 的注册门消解：`reflected_property in document.createElement(type)` 守卫位于 `test()` 注册**之前**，skip 不产结果——chrome 无此反射 ⇒ 那些组合不进总数（1846 < 全矩阵 3600 的原因之一）。我方 `in` 泄 true ⇒ 组合进跑、getter 未实现全败。收口方向是「真值对齐 chrome 使案 skip」而非「扩 getter 面使案 Pass」——后者会让 input-invalid 反红（语料互斥）。
