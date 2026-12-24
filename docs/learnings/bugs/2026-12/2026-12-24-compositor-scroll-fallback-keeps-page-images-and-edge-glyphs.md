---
date: 2026-12-24
modules: apps/browser, render-foundation
---

# compositor 滚动回退必须保留跨上沿字形和页面图片

## 问题

ZeroBrowser 生产 GPU 窗口打开 morning.work 时，静止帧排版正常。滚轮滚动期间页眉文字整行消失，跨视口上沿的标题只剩笔画残段；RSS 图标也会闪没。停下后 compositor 确认视口位图，画面又恢复。product-smoke CPU 路径不走这条交互滚动。

## 根因

滚动偏移尚未被 compositor 确认时，浏览器不用旧视口位图平移，改画 `last_render` 全文档图元。

1. `append_webview_primitives` 用 `top < clip_top` 丢掉任何上沿超出视口的字形。页眉和首行因此整字消失，下划线和背景还在。
2. `commit_compositor_frame` / dma-buf 提交会 `image_cache.clear()`。页面 `<img>` 像素和 compositor 位图共用这张表。回退路径再画 `last_render` 图片时缓存已空，RSS 图标消失。

停下后 `compositor_scroll` 对上当前偏移，窗口切回视口位图，字形和图片一起回来。

## 解决

- 字形裁剪只丢完全在视口外的字；跨上沿的字交给光栅器。回退期间 overlay 重放 chrome 条带，挡住伸进工具栏的墨迹。
- 提交 compositor 视口位图和 present 位图时只替换 compositor 自己的缓存项，保留页面图片。顺序键用 `insert_unique`，避免盖掉 `simple_hash(src)`。
- 回归：`append_webview_primitives_keeps_glyphs_straddling_clip_top`、`compositor_commit_keeps_page_images_for_scroll_fallback`、`compositor_present_keeps_page_images_when_sequential_key_collides`、`insert_unique_skips_occupied_sequential_keys`。
- 交互滚动必须在真实 GPU 窗口抓帧；静态截图和 product-smoke 证明不了滚动中的回退路径。
