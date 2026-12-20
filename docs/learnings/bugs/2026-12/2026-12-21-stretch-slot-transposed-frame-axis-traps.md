---
date: 2026-12-21
modules: layout-engine, css-writing-modes
---

# 布局期槽写的两处轴陷阱：交换帧物理直写落错轴、% margin 基按自身书写模式定向

## 问题描述

刀⑭（stretch() height 槽定值链向下传播）踩中两个独立轴陷阱，都只影响竖排/正交场景：

1. **交换帧物理直写**：布局期 pass 向 taffy style 写物理轴值（`size.width`），
   但树构建 converter 对「父书写模式为 vertical」的子整段调用
   `apply_vertical_writing_mode` 轴交换（taffy width＝CSS 行内轴＝物理高、
   taffy height＝CSS 块轴＝物理宽），提取层再反交换还原。物理直写的槽值落
   错轴：探针签名＝**物理宽 0、物理高恰等于写入值**（`width:stretch(150px)`
   竖排父下实测 w=0 h=150）。
2. **% margin 基按自身 wm 定向**：`margin-*` 百分比基＝**包含块**的行内尺寸，
   按 **CB 自身**书写模式定向（CB 竖排→行内尺寸＝CB 高；CB 横排→＝CB 宽），
   与**元素自身** wm 无关。首版按 `s.writing_mode`（元素自身）定向：同模竖排
   案（block-size-vertical-001）碰巧全对，正交流案（inline-size-orthogonal-
   001，竖排子＋htb CB）基错 200%——基线绿案当场翻红。

## 根因分析

- 陷阱 1：布局期 pass 与树构建的帧约定没有共享单一出处；R5498 根帧转置与
  R6922 正交 flex 物理帧域让「同一 taffy 字段」在不同子树语义不同。
- 陷阱 2：css-writing-modes-3 §5.2 的「inline size of the containing block」
  读成「元素自身行内尺寸」；两条 WPT assert 交叉（vertical-001 vs
  orthogonal-001）才能把「按 CB 定向」钉死——单案验证会漏。

## 解决方案

- 槽写统一走 `assign_stretch_slot(slot, swapped, dim)` 一处映射，`swapped`
  gate＝**父**书写模式（与树构建 build 同口径；R6922 物理帧域 FIXME 另刀）。
  新布局期 pass 往 taffy 写尺寸/边距前先问「这棵子树的 taffy 帧被换过吗」。
- % margin 基 gate＝父（CB）wm。排查此类问题时**同族全案基线+复跑**是最低
  成本探针：刀⑭ 家族 37 案跑一轮就把翻红案暴露（single-case 验证会漏）。

## 避免方式

- 触碰 writing-mode 相关布局语义时，区分三个书写模式：元素的、CB 的、根帧的；
  每个 % 解析规则先钉「按谁的 wm 定向」，找两条轴镜像的 WPT assert 交叉验证。
- 布局期 pass 新增 taffy 写形时，先 grep 树构建的轴交换 gate，确认目标子树
  帧态，勿假设 taffy 字段＝物理轴。
