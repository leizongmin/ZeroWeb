---
date: 2026-12-08
modules: zero-engine
---

# 永不 drain 的直连单测对记账批撑开 pending 窗敏感

## 问题描述

刀233 收养注册使 englib 5 名单测 P2F：`image_map_element_from_point` 的 elementFromPoint 从快照语义（图外点返回 null）翻到视图现算真布局（返回 BODY）。

## 根因分析

`__zw_getBoundingClientRect` 的 pending 臂门＝「队列长 > applied 游标」。engine 直连单测从不 drain 队列，收养注册批（纯 BindHandleToSel 记账）把 pending 窗**永久撑开**，全页面 gBCR 从空快照语义翻到视图现算。draining 流（真实渲染管线）每 execute 游标追平、窗口即闭，故该翻转只在直连单测显形——「仅在单测红」恰是记账批污染的指纹。

## 解决方案

- pending 窗门按变异 kind 实判：共享 helper `pending_window_has_real(queue, applied)`——`[applied..]` 尾存在非 BindHandleToSel 变异才开窗；三处 gBCR 窗门统一换用。draining 流行为不变（真实变异照常开窗），记账批不再撑窗。
- 结构根（html/head/body）每页经 document.body/head getter 必注册＝纯记账噪声，在注册 gate 直接排除，同时省每页 2 笔 drain 批次。
- 通用原则：给「按窗口/游标差判断状态」的门引入新变异 kind 时，须考虑永不 drain 的调用方（直连单测）——门条件应对 kind 实判而非仅对数量计数。
