---
date: 2026-12-21
modules: layout-engine
---

# 正交混排 extent 重算不得覆写 flex/grid item 的容器裁决尺寸

## 问题描述

WPT css-flexbox `flex-item-{min,max}-width-min-content` 双案红：htb row flex 容器
（height:100px）内的 vertical-rl item（`min-width:min-content; flex-basis:0`，
含一个 `width:100px` 空子）应渲 100×100 绿方块，实际物理高 0、页面全白。
初诊方向（flex item 主轴关键字预解析臂缺失）被证伪——R4149 关键字钳制臂
（`apply_intrinsic_content_sizing` 的 is_kw_clamp 写 taffy min_size 约束）本就
覆盖 flex item，solo 变体矩阵里同形非竖排 item 宽度钳制正常（w=100）。

## 根因分析

逐层二分定谳（kill-switch 逐个关垂直 pass → 插桩夹逼 extraction 相位 → solo
变体矩阵）：

1. taffy 链全绿：tree build 交换帧正确、taffy item exit (100,100)、extraction
   读到 (100,100)。塌陷在 extraction 之后的 box 树改写层。
2. 写点是 `orthog_mixed_block_extent`（vertical_block_flow.rs，R4453 混排
   extent 修正 pass）：`ZW_MIXED_EXTENT=0` 时 item/child 双复原，其余 7 个垂直
   pass 均排除。
3. 病理是**轴混写**：vrl 盒在 htb 父下，物理高＝行内轴；该 pass 的 vrl 容器臂
   `orthog_mixed_vrl_container_extent` 用「max 子 y+height」当内容基覆写物理高。
   本形子是 htb 空盒（100×0），max y-extent＝0——但这个 0 是行内轴的内容基，
   而 item 的物理高不是内容基：css-flexbox-1 §9.4 align-items:stretch（默认）
   自 definite 容器高取得 **definite 交叉尺寸 100**。pass 把 flex 裁决的尺寸当
   块容器内容基覆写掉。

结构性教训：通用启发式修正 pass（按块容器语义估 extent）与容器布局权威
（flex stretch / grid area fill）冲突时没有域门；块容器域的修正对 item 子树
是错语义。与「converter 映射 display 与 pass gate 清单失同步」（2026-12-21
patterns 判例）同谱系：pass 预筛清单缺一个域，静默覆写。

## 解决方案

walk 调用点域门：父 display Flex/InlineFlex/Grid/InlineGrid（与 tree.rs
`is_flex_grid_item` 同判据）时跳过 `orthog_mixed_vrl_container_extent` 调用
——item 尺寸由容器布局裁决，R4453 块容器正交域零触及。css-flexbox 域
27F→25F 双案翻绿，writing-modes/grid/position/sizing 四域基线平价。

排查方法论要点（可复用）：

- 垂直书写模式盒的「物理宽/高」先翻译成轴语义再推理：vrl/vlr 物理宽＝块轴、
  物理高＝行内轴；htb 父 row flex 容器内 item 的交叉轴＝物理高。
- 「reftest 红但中间层全对」→ 用 kill-switch 逐 pass 二分 + extraction 相位
  插桩夹逼（taffy exit 值 / extract 读值 / 终盒值三点），把写点夹在 box 树
  改写层，再对 pass 家族逐个 kill-switch 归因，不要按文件猜臂。
- solo 变体矩阵（同形非竖排对照）先排除主嫌臂，再对残余轴做正交归因。
