---
date: 2026-12-24
modules: zero-layout-engine
---

# IFC 回填长高后，兄弟位移若只贴到前盒底边会吃掉已折叠的正 margin

## 问题描述

morning.work 文章页首屏几何接近 Chrome，滚过首屏后标题和代码块整体上移。修复前第 4 个 `pre` 在 y=2557.7，Chrome 为 2579.1；`h2`「总结」在 5043.7，Chrome 为 5154.3；`#footer` 在 5435.7，Chrome 为 5610.1。各 `pre` 自身高度与 Chrome 一致，丢掉的是兄弟之间的间距：例如 `pre` 后的 `p` 间距变成 0，文章 `margin-bottom: 4em` 也被吃掉。

最小复现：

```html
<pre style="margin:0"><code style="display:block"><span>hello</span>
world</code></pre>
<p style="margin:16px 0">AFTER</p>
```

旧实现里 `p` 贴在 `pre` 底边，gap=0。

## 根因分析

`pre` 内的块级 `code` 加 `span` 会让 taffy 先低估 `pre` 高度。`shift_siblings_after_ifc_grow` 里的父高回填把 `pre` 长回内容高后，后续兄弟仍停在长高前的位置。位移 pass 发现重叠时，块级 next 的目标写成 `prev` 的 border 底（`margin_target = 0`）。

块级 next 的 `margin-top` 本来已经算进自身 y。只把重叠收到 border 底，等于把已经折叠好的正 margin 再减掉一次。inline-level next 当时已经用 `prev.margin_bottom`，块级 next 没有对等处理。

`ZW_IFC_GROW_SHIFT=0` 会连父高回填一起跳过，`pre` 停在低估高度，不能当作“关掉位移就能对齐”的证据。归因要看回填之后的兄弟间距，而不是只看 `pre` 盒高。

页脚栏宽和二维码尺寸是另一条 flex min-content 问题，不在这次位移里。

## 解决方案

只有前序盒在本 pass 递归里长高时，块级 next 的目标才改回声明 margin 的折叠值 `max(prev.declared_margin_bottom, next.declared_margin_top)`。未长高时仍收到 border 底。不能无条件用 used `margin_bottom`：clearance 泄漏链和已吸收的 `margin-top` 会被再推开一次，r1316 / r1393 / r5396 会红。负 margin 仍不走这条下推。

回归：

- `pre_block_code_span_keeps_following_paragraph_margin`
- `grown_block_keeps_collapsed_margin_before_flex_sibling`

旧代码上这两条分别得到 gap=0 和 gap=46；修复后分别回到 16 和 64。

## 如何避免

- 长高位移的目标应保留兄弟间已经折叠的正 margin，不能只消除 border-box 重叠。
- 给 `shift_siblings_after_ifc_grow` 加臂时，同时核对 inline-level next、块级 next、flex/table 作为 shiftee 的目标是否一致。
- 页面后半段整体上移时，先比兄弟间距和盒高。盒高对齐而间距丢失，优先查回填后的位移 pass。
