---
date: 2026-12-04
modules: zero-engine
---

# shim 孤立 proxy 句柄复用悬垂——remove 释放句柄被新元素复用后陷阱串线

## 问题描述

刀171（wptfyi-html popover focus 还原）让 WPT `popover-focus.html` 的
focus test 首次存活到「Remove from the document」块（`popover.remove()` +
`document.body.appendChild(popover)`）后，同页后续测试出现跨元素属性串线：
`popover.id = 'popover-id'` 写到另一个 div 上；`document.querySelectorAll
('body > [popover]')` 计数从 10 递减到 7（元素丢失 `popover` 属性）；闭包
proxy 的 `data-test` 读回别的 div 的值；QSA 列表中身份命中位翻转
（@N↔NONE）。位移恒为 **+2**：div14 闭包读 div23、div19 闭包读 div25。

## 根因分析

remove 释放的句柄被后续新建元素（dialog、button）复用；页面对旧 div 的
闭包 proxy（孤立对象，已不在 `_proxyCache` 规范位）陷阱解析按句柄取节点，
落到复用者身上。＋2＝复用序两槽（modal 块的 dialog ＋ invoker button）。
三个叠加条件缺一不可：

1. 页面对 remove 前的元素持有闭包引用（WPT 测试闭包 `popover` 变量）；
2. remove 与 re-append 之间有新元素创建（句柄池复用窗口）；
3. 孤立 proxy 的陷阱仍按句柄活性解析（无 dead 印记拦截）。

刀170 及以前该路径从未在同页走通——focus test 在更早的 ESC 断言就失败
退出——所以 bug 存在多年未暴露。**修复（还原类）让页面走得更深，是暴露
既有缺陷的典型形态**：A/B 的 P→F 不一定是新逻辑回归。

## 解决方案

刀171 未修句柄生命周期（深层手术，另行开刀），先以诊断法定谳归因：

- **census 三件套**：注入 promise_test 打印 QSA nList＋闭包 `data-test`
  对账＋MO（attributes＋childList）落点——一次运行同时拿到串线方向、
  位移量和真实写入目标。
- **HEAD 二进制对照**：stash 改动→重建 runner→跑同一诊断页→unstash。
  HEAD 零串线（nList 恒 10、dataTest 全对）即证明「WIP 揭盖既有 bug」
  而非「WIP 引入」——勿靠静态推演断案。
- 防御方向（待实施）：句柄释放推迟到无孤立引用（WeakRef 注册表）或孤立
  proxy 陷阱按死亡印记短路；复用序扰动会改变位移量，勿以固定＋2 写死
  断言。
