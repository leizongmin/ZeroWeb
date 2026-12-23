---
date: 2026-12-23
modules: style-system, layout-engine
---

# UA 声明注入会翻转下游 resolved-value 门

## 问题描述

刀k527 向 style-system 注入 HTML 渲染规范 UA 样式表表单控件臂（`box-sizing: border-box` 等，specificity (0,0,0)）后，`select` 的 aspect-ratio 宽度转移臂全部失效：该臂的门条件是
`!matches!(resolved.box_sizing, BorderBox)`，而 UA 注入后 `resolved.box_sizing` 对 select **恒为 BorderBox**，门恒关死。表现为既有的 `semantics/forms` select 宽度转移行为批量回归（A/B 电池 sem-forms 腿先出 −150 形，后勘为门关死＋截断散布叠加）。

## 根因分析

这是一类结构性问题而非孤例：**resolved 值同时承载两层语义**——「作者级联的最终值」和「全层叠（含 UA 注入）的最终值」。既有代码用后者做门判时，隐含假设是 UA 层不会注入该属性。任何新增 UA 声明臂都会静默改变所有以 `resolved.*` 为门的下游分支的真值，且不产生任何编译期或单测信号，只有行为 A/B 能暴露。

本次排查还叠加了一个放大器：门关死造成的迁移面（select 族）与巨页截断散布（select-event.html 每 run 丢 79~150 条 ABSENT）在同一条腿上混出，`Pass→ABSENT` 方向在相邻两轮间反转，容易把门回归误读成散布。判别靠 solo 双臂×2 轮恒等（selev 276P/3F 双臂恒等）排除散布后，门差异才显形。

## 解决方案

门判改按**作者级联层**取值：在 `expanded_with_layer` 中按 layer 过滤作者声明后再判（k527 落地为 `author_border_box`）。由此得到可复用规则：

- 在 style-system 新增 UA 声明臂前，先 `grep` 全仓以该属性 `resolved.*` 值为条件的门/分支（本次 `box_sizing` 命中宽度转移门一处），逐个确认语义应取「作者层」还是「全层叠」；取作者层的门必须在注入前改写。
- 同理适用于未来向 UA 层注入 `text-align`/`overflow`/`text-indent` 等臂：下游按 resolved 值做分支的代码都是潜在翻转面。
- 验证上，UA 注入刀的 A/B 电池必须包含既有依赖该属性 resolved 值的行为腿（本例＝sem-forms select 腿），不能只看目标簇页。

## 关联

- 刀k527 收账：`docs/goal/wptfyi-html/master.md`（2026-12-23 当前状态条目）。
- 散布判别方法：巨页 `Pass→ABSENT` 双向漂＝截断散布，solo 双臂×2 轮恒等才可排除（同 `family-leg-timeout-bilateral-scatter-solo-matrix` 案）。
