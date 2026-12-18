---
date: 2026-12-19
modules: layout-engine
---

# collect_items 发射端锚会被 remeasure_inline_only_containers 局部 IFC 丢弃

## 问题描述

刀 k383㊳ M1 尝试在 style 层加 `display_pre_blockification` 字段、
collect_items.rs 发射端记录锚、R5166 walk 消费，意图复活 fixed OOF 静态
位锚。发射端全部生效（STYLE dump 与 OOF-ARM trace 实证段级 IFC
`items=[T("XX"), OOF]` 照常产生），但消费端零命中——fixed 静态位依旧
全留白。

## 根因分析

RECORD backtrace 定谳：发射出的锚所属的 IFC 不是主建流行，而是
`remeasure_inline_only_containers`（inline_finalization.rs:6024）在深路
径上对 inline-only 容器做的局部重测（本例 container＝relative span，
NodeId 12，锚坐标还是段局部坐标 (40,0)）。这条局部 IFC 的产物被
remeasure 通道自用后丢弃，canonical merge（inline_finalization.rs:2451）
对它零命中——锚记录有写入端、有消费端，但两者被 remeasure 通道隔断，
形成「字段生效、trace 可见、行为零变化」的断链。

## 解决方案

- 给 inline 流锚类改动做勘形时，不能只验证发射端（trace/dump 在），
  必须确认锚所属 IFC 的实际发射者与产物去向；RECORD backtrace 是定位
  发射 IFC 归属的直接手段。
- 深路径 remeasure/局部 IFC 是「发射端生效但行为零变化」断链的高发区：
  消费端 merge 零命中＋发射 IFC 归属 remeasure＝该改动在此架构下不可
  达，应回退而不是继续加码（k383㊳ M1 整体回退，不入 face）。
- 相关证据链见 `.acceptance/wptfyi-css/k38341/NOTES.md`。
