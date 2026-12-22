---
date: 2026-12-21
modules: engine
---

# 动态插入元素的真实取回触发点在 lazy 消费读，不在属性变更钩

## 问题描述

gen referrer-policy 语料的 iframe-tag 场景全数失败：嵌套帧导航 SWCO 缺省
政策＋full-URL referrer 发射（run22 244F）。第一版修复把政策 flags 接进
part04 setAttribute('src') 变更臂——12 场景定向跑仍全红，形态纹丝不动：
`document.referrer` 恒全父 URL、线缆零 Referer。

## 根因分析

语料契约：common.sub.js `createElement` 对 iframe（非 img）在 appendChild
**之前**设 attrs。setAttribute('src') 时元素 detached，
`_zwIframeNavigationConnected` 门恒 false，属性臂永不触发。动态插入
iframe 的真实取回触发点在**消费链**：`_zwStartConnectedIframe` 的 _defer
回调首读 `frame.contentWindow` → R115 getter 懒建 entry
（`_zwLoadIframeEntry(key, src, {})`——flags 空的断链点）。修臂前先勘定
触发点，否则修复全数空转。同名陷阱：swap-origin 重定向场景的判据读嵌套
帧 DOM `document.referrer`＝最终取回外发值——只修线缆 Referer 不回写
`flags.referrer`（entry finish `doc._zwReferrer` 源）断言不动。

## 解决方案

- 修复落点跟着真实触发点走：R115 懒建臂接政策 flags（主世界 helper
  `__zwMainNavFlags`），属性变更臂只是次要消费面（IDL 直改 src 的语料）。
- 重定向链逐跳重算（镜像 fetch 重定向链的 set-request's-referrer-policy-
  on-redirect 判定，referrerSource 链式语义）后，把终值回写
  `flags.referrer`，finish 才能落对 `doc._zwReferrer`。
- 门控用 flags 上是否带 `policy` 键：无键调用方（a-tag/帧族既有绿面）
  逐字节零触碰，避免邻域回退。
- 定位法：探针直接观察「断言值形态」（全父 URL＝缺省分支、origin＝flags
  生效）反推 flags 是否到达 finish，比逐环节埋点收敛快。
- 政策/重算类修复启用门（flags 带 policy 键）对既有绿面有全局效应：改动后
  先跑改动前全绿的桶（gen/iframe）验零回退再扩面。本轮 probe-iframe 22F
  回退根因＝空 source 伪造：上一跳外发值空时 `_zwUrlOrigin('')` 回落
  `_zwCurrentHref()`（单 realm 换槽＝top 页 URL），重算凭空造 origin 形
  referer——旧绿面靠 30x 剥头走语料 undefined 允许面，伪造值反而翻红。
  spec 判定「referrer source 为 null → 恒不发 Referer」，重算门须加非空源
  前置条件。
