---
date: 2026-12-24
modules: engine
---

# part28 accname 覆写层丢 k236 RT 消费子域——同名词覆写必须接住被覆写面的全部消费臂

## 问题

shadow-dom/reference-target 的 computed label 面（dom-mutation 11F／label-for 5F／label-descendant 12F）：`test_driver.get_computed_label` 对 aria-labelledby 指向 shadow host（shadowrootreferencetarget）的输入框恒返空串。页面侧逐件探针全通（host 可查／SR.referenceTarget 在／SR.getElementById 命中／label 文本可读），`__zwComputedLabel` 却返 ""。

## 根因

双层同名词：part05 k236 的 `__zwComputedLabel`（RT 链式消费——labelledby 源经 `_k236RtSource` 解析、closed 根走注册表）被 part28-a11y-role-accname.js **无条件覆写**（part05 版仅存 `_prevComputedLabel`）。part28 的 2B labelledby 递归只走 light DOM——host 的 light 子被声明式模板消费后恒空，名称住在 SR 内 RT 元素；其 reflection 回落臂（调 `_prevComputedLabel`）只挂在 `ariaLabelledByElements` 数组非空门下，attr 面（aria-labelledby 属性）无数组同步时不触发——open 根 + attr 面整域假空。closed 根页面恰因属性→数组同步存在而经旧路救起，形成「closed 绿 open 红」的误导性分布。

排查中的关键信号：对 part05 插桩后 labelledby/accText 打点**零输出**而 rtSrc 打点有输出——插桩层不是执行层，应先 grep `globalThis.<同名>` 找覆写点再下探。

## 解决与避免

- 修复（刀k543）：覆写层补承接——①2B ref 为 RT host 时经公共面链（open SR 视图三态，closed 交注册表回落臂）对目标递归；②2D 原生 label 关联臂对 shadow 树内控件且自收集空时委托 `_prevComputedLabel`（part05 内 k237 `_zwK237LabelsOf` 已有 RT 透传关联核心，.labels 关联域绿面同源）。
- 避免方式：增强型覆写（wrapping/enhancing）一个 shim 全局入口时，枚举被覆写函数的**全部消费子域**（attr 面／反射面／注册表面……）并在覆写版逐域对账——「被覆写版只在某子域可达的机制」在覆写后成为孤儿。回落臂的门条件（这里是数组非空）就是子域覆盖的边界，收窄门＝丢域。
- 排查方式：分段探针把逐件事实塞 test 名（顶层求值，勿在 test 回调内拼名）；shim 内部插桩用 console 通道（`ZW_SHAPED_ADVANCE_TRACE=1`），**打点零输出先怀疑覆写层**而非机制失灵。

## 关联

k236/k237（accname 首建）→ part28 增强（本刀前）→ 刀k543 承接收口。同类层级陷阱见 [[part03-in-preset-combo-branch-shared-base-leak]]（共享底名单的收窄盲区——两案共性：改一层漏另一层消费者）。
