---
date: 2026-12-08
modules: wpt-runner, engine/js-dom-shim
---

# 探针流迹栈捕获扰动时序敏感测试族——插桩态 A/B 不可与 clean 态对账

## 问题描述

刀k258 家族腿（popover-focus* 79 测试）带 `__zwK258T` 流迹跑出 51F/28P（vs k257
终态 49F/30P ＋2F），逐名 diff 定位到「Opening dialogs as popovers」corner cases
两笔 Pass→Fail；流迹撤除、同代码重构建后复跑得 49F/30P、逐名零翻转。＋2F 完全由
插桩自身产生，与三层修复无关。

## 根因分析

流迹写法 `push(String((new Error('k258')).stack || '')...)` 挂在 `_zwHidePopover`
入口——每次 hide 捕获一次栈（`Error` 构造＋字符串拼接＋全局数组增长）。该家族的
失败域由 hidePopover 焦点还原的**延迟落地时序**承载（还原经 promise reaction，
落在下一 showPopover focusing steps 前后的竞态窗），每次 hide 增加的微任务级分配
改变反应队列交错，把边界测试推过线。探针读数（`TRACES:` dump）与状态位图因此
同伪：插桩态的 +2F 是插桩的函数，不是代码的函数。

同类前科：k257 证据已记「脚手架扰动 Root B 时序」（zz-probe-k257c/g 与真实页
S1 提前分叉）；本例升级为**埋在引擎 shim 内的流迹**也能扰动——观测代码在热路径
（每 hide 一次）时等价于改了被测系统。

## 解决方案

- 插桩态与 clean 态不得互为 A/B 基线；结论只能出自流迹撤除＋重建后的 final
  二进制（指纹负向核 `__zwK258T`＝0 后再跑对账腿）。
- 引擎 shim 流迹避免每调用 `new Error().stack`；高频路径改计数器/布尔回写，或
  只在探针页 JS 侧（shim 外）记录事件序。
- 时序敏感域（焦点还原、deferred reaction 窗、rAF 竞态）的 leg 读数以 final
  二进制为准；插桩态读数只用于机制定位（因果方向），不用于状态记账。
