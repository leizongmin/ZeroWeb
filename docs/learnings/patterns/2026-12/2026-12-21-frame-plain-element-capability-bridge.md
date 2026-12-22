---
date: 2026-12-21
modules: engine
---

# 帧工厂 plain 元素能力缺口按 own-face 桥接补齐

## 问题描述

iframe 帧文档（`_zwMakeIframeDoc`）的 `createElement` 走 `_zwIframeCreateElement`
plain 工厂，产物是字面量对象。native-install 页其原型链为原生
FunctionTemplate 链，原生方法对 plain 接收者拒调或静默返回 undefined：
能力缺口成串出现——`click`/`dispatchEvent`（刀rptag2，a-tag 族 0P）、
`img` 的 src 装载管线（刀rptag3，img-tag 族 12 场景全挂死）、
`canvas.getContext`（返 undefined，decodeImageData 全灭）。每补一个
tag 面就撞出下一个缺口，且失败形态各异：事件挂死页级 Timeout、
undefined 属性 TypeError 经 postMessage error 通道回传顶层。

## 根因分析

帧世界元素生命周期与引擎主世界 proxy/`_zwMEl` 工厂完全分叉：装载管线
（native script/iframe/img loader）、激活管线（click→导航）、canvas
上下文机制均以 handle/proxy 为前提，对 plain 字面量不可达。语料契约还
会放大缺口：common.sub.js `createElement` 对 img 在 appendChild **之后**
设 attrs（防 append 前完成装载），append 桥对 img 永远看不到 src，
装载触发点只能落 setAttribute 的 src 更新钩。

## 解决方案

- 缺口统一按 own-face 桥接：工厂内按 tag 直落 own 方法，遮蔽原生链。
  click→`_zwMElClickFace`（part03 导出），dispatchEvent→
  `EventTarget.prototype.dispatchEvent`，canvas getContext→`_zwMakeCtx2d`
  独立机制（host handle '0' standalone 形），img src→新装载臂
  `_zwFrameImgSrcLoad`（win.fetch→blob→decodeImageBitmap→wire→
  `__zwImgWireByUrl5277`/`_zwAvailableImages`/own 尺寸→load/error 派发）。
- 装载臂复用 fetch 通道（帧政策机器→responder 真请求头回显），与
  fetch/xhr/script 绿面同源；不要给引擎侧另开预计算 referer 臂
  （secfeat_image_arm 的 page_url+doc_policy 案级预算对帧语境错误）。
- 排查时用 `__zwTagDbg` 环＋runner eprintln 探针点定谳阶段（装载未
  触发 vs 已触发断在 decode），单页定向 FILTER 逐环收敛；收口全剥。
