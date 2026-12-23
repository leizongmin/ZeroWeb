---
date: 2026-12-24
modules: crates/layout-engine,crates/taffy-local
---

# 替换元素百分比 max-width 的 min-content 仍按固有宽，flex 右栏被二维码撑开

## 问题描述

morning.work 文章页 `#footer { display:flex }`，左栏 `flex:3`、右栏 `flex:1`，二维码 `max-width:100%`，原图 258×258。视口宽 800 时 body 内容宽 752。Chrome 栏宽 564 / 188，图约 169×169。ZeroWeb 为 520 / 284，图仍 258×258。

隔离页上，`width:min-content` 包一张 `max-width:100%` 的图，Chrome 得到 0×0；去掉 max-width 则保持 258。无 max-width 时 ZeroWeb 右栏同样被图撑开。

## 根因分析

不定宽包含块上，百分比 `max-width` 是循环百分比。`width:auto` 的替换元素可以把 used 宽收到 0，因此 min-content 贡献应为 0。ZeroWeb 有三处仍回报固有宽：

1. IFC min-content 测量把容器宽当成 0，百分比钳制没有生效。
2. taffy `determine_content_based_container_width` 对已写成 definite 的替换子宽直接取值。R2428 在 both-auto 时把固有宽写成 definite。
3. 叶测量 R5329 在 MinContent 下回报固有宽。

只改 min-content 不够。定宽后再钳宽时，高度仍停在固有高；后续兄弟仍按旧图底定位。页脚上图已是 169 高，说明文字却停在 258 之后，中间空出约 89px。

按子盒底回缩所有 auto 高祖先会误伤段落：行内文本不在子盒里，段高会被收到 `strong` 一类行内盒的高度。

## 解决方案

`ZW_REPLACED_PCT_MAX_WIDTH=0` 可回退。默认打开：

- MinContent 且 `width:auto`、`max-width` 为百分比时，min-content 贡献为 0。
- 定宽后按 max-width 钳 used 宽；高度 auto 时按固有比回传。
- 只在被钳盒的祖先链上，把位于旧底边之下的后续 in-flow 兄弟上移，并把 auto 高收到内容底。row flex 容器按 item 内容高重算交叉尺寸，不按块流位移并排 item。
- 回归：`crates/layout-engine/src/engine/tests/morning_footer_flex_tests.rs`。
