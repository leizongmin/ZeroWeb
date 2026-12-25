---
date: 2026-12-25
modules: engine, webview, renderer
---

# iframe 评论绘制会重复、空白，图标也会落成色块

## 问题描述

#343 合入后，morning.work 文章页的 Disqus 评论在 GPU/Auto 窗口里仍会把标题、
排序行和底栏画两遍。论坛请求成功后，评论区还会偶发空白。iframe 内 Login、
社交和底栏图标经常只剩色块。

## 根因分析

同一条评论 iframe 先按 handle `@__n27` 入缓存，后按 id 选择器 `#dsq-app…`
再导航一次。Lounge 的 `renderLayout` / `initUIComponents` 会再追加导航和底栏，
所以窗口里出现两套 UI。

预算渲染若走普通 `external_script`，Disqus 占着 JS worker 时主循环会等到
35s 通道超时。评论帧即使已经栅格化，也发不出去。

后续 deferred batch 重建如果重锚列表漏掉仍存活的 iframe handle，Disqus 再写
`height` 会被 `unresolvable handle` 跳过。iframe 内容高度停在 0，
`paint_iframe_element` 直接返回，窗口评论区保持空白。

子文档栅格原先不取 `<img>`、CSS `url()` 和 `@font-face`。Disqus 图标走
`font-family: icons` 和图片，所以只画出占位色块。

## 解决方案

iframe 缓存按 handle 和选择器互认。动态外链脚本在取回前记入只跑一次的集合。
iframe 收集最多等 200ms，未完成的结果留到下一拍；预算渲染不再同步收集。
deferred batch 重建按身份重锚仍存活的元素 handle，选择器只作回落。
iframe 栅格补取图片、背景图和 `@font-face`，并加上数量和字节上限。

回归：`deferred_batch_rebuild_keeps_iframe_handle_without_reanchor_selector`、
`later_deferred_batch_keeps_iframe_handle_omitted_from_reanchor`、
`iframe_content_window_survives_handle_to_id_selector_rebind`、
`srcdoc_iframe_paints_child_document_image`、
`srcdoc_iframe_paints_child_document_font_face`、
`iframe_paint_collect_timeout_keeps_previous_documents`。
