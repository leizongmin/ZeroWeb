---
date: 2026-12-19
modules: layout-engine
---

# display 块化翻面后必须同步清扫 OOF 通道门

## 问题描述

k383⑭（c95de2fda）在 style 层把 `display:inline` 的 OOF（out-of-flow）子
统一块化（`resolved.display = resolved.display.blockified()`），使
`position:fixed` 与 `position:absolute` 同落块流 OOF 域。翻面本身零回归
（recon net 零扰动），但 css-position static-position 页族 6 页此后从未
通过——挂账措辞「⑭ −7」被误读为回归近两轮，实际是⑭改变了域归属后，
下游三通道 abs-only 门（R4017/R5227/垂直臂）把 fixed 静态位全域留白：
fixed 子被块流收编却没有任何通道给它定 static position，恒落 taffy
原点。

## 根因分析

style 层翻面（blockification）改变的是「哪些盒子进入哪个处理域」，而
下游处理域的入口门写的是旧的归属判据（`child.is_absolute`）。翻面不会
让旧门报错或漏 assert——它只是静默缩小了门的覆盖面。探针可见的形态是
「同结构 abs 正常落位、fixed 恒原点」，而 base 双臂 solo（翻面前代）
显示该页族本来就 0P——证明是缺口非回归。

## 解决方案

- 翻面类改动合入后，grep 全部下游通道的 OOF 归属判据（`is_absolute`
  单独出现点），把门扩展为 `(is_absolute || is_fixed)` 并按语义决定
  是否需要写向限定（本例垂直写向归 postprocess 10.5 垂直臂）。
- 判定「挂账数字」性质前先跑双基线臂 solo：基线代同挂＝预存缺口
  （新刀机会域），基线代通过而 face 挂＝回归。挂账池措辞不构成归因。
- 修复形态：abspos.rs R4017 门＋horizontal-tb 容器限定、R5227 门扩、
  inline_finalization.rs 记录端门扩、postprocess.rs 10.5 新垂直块流臂
  （kill-switch `ZW_VM_FIXED_STF`）；钉测按 WPT 页双文档等值契约
  （fixed 静态位＝in-flow 假想位）逐字形锚定（R6941，commit
  c7bfe5ea7）。
