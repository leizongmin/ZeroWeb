---
date: 2026-12-06
modules: style-system,layout-engine
---

# logical sizing htb 槽钉死的「同错自洽通过」假象与 frame 版延迟臂的净负账本

## 问题

`css/css-multicol/multicol-span-all-rule-002.html`（30.00% fresh 红）绿块全缺。layout-dump 显示 vertical-lr section 的子盒 `h=80 w=0`：`block-size:80px` 落在物理 height、auto inline-size 缩 0，零宽盒不画。同族 rule-001（horizontal-tb）却 0.00% 通过。

## 根因

cascade 的 `canonical_property_name`（style-system/src/cascade.rs）把 logical sizing 六属性（inline-size/block-size 及 min/max 变体）canonical 化钉死 horizontal-tb 槽位（block-size→height）。垂直书写模式下 CSS 要求按**元素自身 writing-mode** 映射（css-writing-modes-3 §7.1：vertical-lr 的 block-size＝物理宽），错轴映射使垂直子树内容零宽。

**关键认知：基线的 WPT reftest「通过」可能是同错自洽假象。** reftest 的 ref 页由同一引擎渲染——若 test 与 ref 两页犯同一个错轴映射错，几何恰好相等即判 PASS（如 `div-*-orthogonal-block-size.tentative` 族：基线两页都画成 110×205，Chrome 实际都应 210×110）。红→绿差分不能证明「从错到对」，绿也不能证明符合规范。

## 修复现状与账本

R5128 已建延迟臂（`ZW_LOGICAL_SIZE=1` 开启）：级联保持 logical 名独立槽位，继承完成后 `logical_alias_physical_slot` 按**帧朝向**映射物理槽（inheritance.rs；`frame_vertical`＝父 wm 判，与 layout tree.rs 帧交换同判据：交换帧按自身 wm 定轴，正交根按 htb 槽约定）。默认关。

2026-12-06 全量 A/B（release 39210 案）：**+14 修复 / −33 新红＝净负 −19**，不可直接翻转默认。新红两类机制：

1. **映射不对称破自洽**：ref 页 logical sizing 在正交根上（frame_vertical=false→htb 槽）vs test 页嵌套子（父 vertical→own-wm 槽），两页分道即翻红（div-*-orthogonal-block-size 三兄弟、grid-size-with-orthogonal-child-001）。
2. **几何变实暴露消费侧 htb 槽读取**：延迟臂让 vertical 子树内容 w≠0，OOF static remap（multicol/oof_static.rs，css-position/multicol static-position ×14）、flex gap-*-lr、text-group-align-vlr、css-break table paint vlr/vrl-rtl 等按 htb 假设消费槽位的路径现形。

## 教训与后续

- 帧交换模型（tree.rs `is_vertical`＝**父** wm）与 cascade 槽位约定是同一根假设的两面；规范正解＝全链 own-wm，须同时改帧判据＋正交根消费侧（abspos/table/intrinsic/vertical_block_flow）＋多列 spanner 竖排层，估值多刀会话（R5128 交接原文「待正交根本地机制支持 own-wm 尺寸读取后再默认开启」）。
- 垂直模式差分新红先分型：不对称自洽破缺（ref/test 映射分层）vs 消费侧暴露。前者修映射层，后者逐消费子系统改 own-wm 读取。
- 单案红锁定后先 layout-dump 拿子盒几何（`layout-dump <substr>`，stderr 输出），`h/w` 轴向错位一眼定谳，避免渲染像素盲猜。
