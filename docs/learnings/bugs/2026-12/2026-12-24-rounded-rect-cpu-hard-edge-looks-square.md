---
date: 2026-12-24
modules: zero-render-foundation
---

# 圆角矩形硬光栅会让 4px 芯片角看起来更方

## 问题描述

morning.work 文章 `.article code` 声明 `border-radius: 4px`。Chrome 芯片角从页底 `#f9f7f4` 过渡到 `#efecea`。ZeroWeb CPU 产品烟测里，`clickfinger` 一类芯片已经发出 4px 圆角矩形，但角上像素从底色直接跳到实心填充，轮廓比方框更硬。布局盒高度已接近 Chrome 的约 20px，差在光栅。

## 根因分析

`fill_rounded_rect` 只按像素中心做圆角内外判定，盒内全写实色、盒外全跳过。4px 曲线穿过的像素没有 coverage，阶梯边在小芯片上特别显眼。GPU 圆角着色器同样 `discard` 曲线外像素，CPU/GPU 都是硬边。

盒级单 `code` 与 Phase A orphan `code` 在注册字体度量后都会发半径 4 的圆角矩形。缺的不是 paint 半径，是共享圆角填充的抗锯齿。

## 解决方案

CPU `fill_rounded_rect` 与 GPU 圆角着色器都按圆角矩形有符号距离算 1px 线性 coverage，并外扩 1px 光栅范围，让分数边和曲线过渡带能写入。整数对齐的直边仍是 0/1。图片圆角裁剪继续用原来的硬判定。回归测试锁定 4px 角出现过渡色，以及文章式单 `code` / orphan `code` 都发出 4px 圆角背景。
