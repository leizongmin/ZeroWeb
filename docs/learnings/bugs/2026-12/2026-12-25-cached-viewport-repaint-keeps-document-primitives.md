---
date: 2026-12-25
modules: engine, webview, apps/browser, apps/renderer
---

# 缓存视口重绘必须发布完整文档图元

## 问题

PR #341 合入后，ZeroBrowser 生产 GPU 窗口打开 morning.work 文章页，静止帧排版正常。滚动后停下约 3 秒，整页变成背景色空白；继续滚轮滚动画面仍空白。首页本次滚动未出现空白。Chrome 同期滚动画面保持完整。product-smoke CPU 路径不走这条交互滚动。

## 根因

浏览器和 compositor 消费的是文档坐标快照，再按当前 scroll 平移。`repaint_cached_viewport` 原先把脏矩形设成当前视口，走 `paint_in_rect`，视口外子树被跳过。滚动离开顶部后，若 iframe 子文档落定、运行时图片补表或 resize 触发这条缓存重绘，发布的图元只覆盖文档顶部。当前 scroll 已经离开顶部时，平移后视口里没有内容，画面变成空白。

未修复的 `origin/main`（任务开始时 `b0620bf93`，已含 #341）文章页日志里，Disqus `embed.js` 已请求成功。空白出现前后 renderer 发布了 `fills=4 glyphs=283 images=1`；正常全量帧约为 `fills=50 glyphs=3425`。本次抓帧在空白后继续滚到底并再等 3 秒，日志最后一帧仍是稀疏发布，画面没有自行恢复。之后 `origin/main` 前进到 `564d07d28`，`repaint_cached_viewport` 仍走视口脏矩形 `paint_in_rect`。该 SHA 上 `zero-browser` 因 `IpcServiceWorkerHost` 未实现 `dispatch_push` / `dispatch_background_fetch` 无法编译，GPU 复测停在可构建的 `b0620bf93`。

`cull_invisible` 不剔除 glyphs。滚动后 glyph 计数从三千多掉到几百，是 painter 只画了视口，不是剔除。

规范：https://drafts.csswg.org/cssom-view/#scrolling

## 解决

- `repaint_cached_viewport` 改为完整文档绘制，再用 `paint_cull_viewport` 剔除；`incremental_paint` 仍只画脏矩形。
- 回归：`cached_viewport_repaint_keeps_below_fold_document_primitives`。
- 交互滚动必须在真实 GPU 窗口抓帧；静态截图证明不了滚动后的空白帧。
