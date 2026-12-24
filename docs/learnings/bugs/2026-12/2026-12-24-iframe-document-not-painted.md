---
date: 2026-12-24
modules: engine, webview, renderer, tests/wpt-runner
---

# iframe 子文档未绘制，评论盒即使撑开也是空白

## 问题描述

morning.work 文章页的 Disqus iframe 在 #340 合入后已经能插入，高度也能到
461。CPU product-smoke、生产 GPU 窗口和 ZeroBrowser Auto 上，作者栏下方
仍然是空白，看不到评论 UI。Chrome 同页能画出 `0 Comments`、登录和讨论框。

## 根因分析

父文档把 `<iframe>` 当替换盒，旧绘制路径只画边框和空白内容区。父 HTML
序列化不含 `contentDocument`，所以即使子文档已经跑完，宿主也没有像素可画。

另外两处共享路径会让空白继续存在：

- renderer drain 的 `apply_dom_mutations_and_render` 不走 handle→selector
  回落。文档换代后 Disqus 用旧 `__n{n}` 写 `height: 461px` 会被跳过，iframe
  停在 `height: 0`。
- compositor 发布走 latest-wins。首帧带上 iframe 栅格后，紧随的无载荷帧会
  把首帧换掉；像素若只在帧内，合成器缓存缺图，内容盒保持空白。

子文档落定往往不改父 HTML，只在父 mutation 时收集会错过导航完成。

## 解决方案

脚本后用 `__zwCollectIframePaintDocs` 收集 live 子文档，绘制期用子
`RenderPipeline` 栅格进 `canvas_images`。没有 live 文档时画静态 `srcdoc`。
iframe 指纹变化时重绘。renderer apply 走持久 handle 回落。compositor 模式下
图片载荷一律走 FIFO `ImagePayloadBatch`。

回归：`srcdoc_iframe_paints_child_document_pixels`、
`live_iframe_document_paints_by_element_id`、
`cached_viewport_repaint_keeps_live_iframe_pixels`、
`renderer_batch_path_applies_iframe_height_after_handle_reparse`、
`compositor_small_image_payloads_use_fifo_batch`。
