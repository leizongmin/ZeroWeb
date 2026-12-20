---
date: 2026-12-08
modules: engine/js-dom-shim
---

# RTL 容器 scrollWidth 不计左向溢出——聚合表 RTL 缺左向扩展，shim 侧首子元素修正

## 问题描述

wptfyi-html 刀k248（invoker scroll 命令臂）首跑时 on-scroll-behavior.tentative.html 的 `page-inline-end works in RTL container` 案仍红：`scrollLeft` 点击后恒 0 不变，而同页 LTR 容器的 15 个滚动案全部翻绿。

## 根因分析

shim 的 `scrollWidth`/`scrollHeight` 真值来自 k217 的 scroll container 聚合表（宿主 render 后经 `__zw_getScrollOverflowArea` 回调填充，runner 探针实测 LTR overflow:auto 容器 sh=sw=1000 真值）。但 RTL 容器的探针实测 **`scrollWidth=200==clientWidth`（左向溢出没进聚合表）而 `scrollHeight=1000` 真值**——聚合表的横向分量只从流起点向 inline-end 方向累计，RTL 内容向左（负坐标方向）溢出时左向扩展缺失，横向滚动容量被低估为 0。任何以 `scrollWidth > clientWidth` 为横向可滚判据、或以 `scrollWidth − clientWidth` 为横向钳制上界的消费面（本刀的 invoker scroll 臂）都会把 RTL 容器的 inline 轴钳死在 0——落位写入被 `newLeft !== oldLeft` 判等守卫跳过，滚动静默失效。

## 解决方案

聚合表属宿主 render 域（渲染流域工作面，双流并行不越界修改），shim 消费侧以首子元素 border-box 宽做容量修正：

```js
var _scChildW = Number(target.firstElementChild?.offsetWidth) || 0;
var _scMaxL = Math.max(scrollWidth - clientWidth, _scChildW - clientWidth, 0);
```

对 LTR 容器 `scrollWidth` 已真值（1000），`Math.max` 恒取同值零行为变化；对 RTL 容器以溢出内容模式（容器＋超尺寸子元素）的真值恢复横向容量。方向语义读取（computed `direction`/`writing-mode`）探针确认页面通道可解析，RTL inline 轴值域钳 `[−maxLeft, 0]`（与 R5365 负值域约定一致）。修正后 16 个滚动案全绿，19 个 no-op 钉面无一破。

## 避免方式

- 涉及横向滚动的 shim 逻辑（滚动容量、钳制、可滚判据），RTL 容器必须单独探针验证 `scrollWidth`——LTR 探针全绿不覆盖 RTL 形（本例首跑即教训：探针 #1 只测了 LTR 容器，RTL 缺口漏到首跑腿）。
- 宿主聚合表补 RTL 左向扩展属根修方向（render 域），修复后可移除 shim 侧子元素修正；移除前先双向探针（LTR+RTL 容器 sw/sh 与子元素宽对照）。
