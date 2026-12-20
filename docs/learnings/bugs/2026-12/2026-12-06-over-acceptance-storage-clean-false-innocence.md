---
date: 2026-12-06
modules: style-system,engine,css-parser
---

# 放行类修复的存储层清白＝假无辜证据（k302b ∞ 形 33 键毒化勘形教训）

## 问题描述

k302b（style-system EOF split 放行）入库后，chain2c 电池揭示 `calc-infinity-nan-computed` 页 33 键 ∞ 形 P2F（rotate/scale/translate/transition-delay gCS 翻 NaN）。排查时用 rlib 直链探针（`apply_property_value_with_quirks` → 读 `ComputedStyle` 字段）验证 10 种 ∞/NaN 形的 apply→存储路径：`Scale(inf)`、`RotateZ(inf)`、`[inf]` 全部存储正确，于是得出「存储层清白 ⇒ k302b splitter 无辜 ⇒ 毒在 engine echo/shim」。该推理错误，随后被判别臂矩阵推翻。

## 根因分析

- **判据错位**：探针验证的是「parse/eval→存储」，而毒在「存储→下游 echo」。对放行类（acceptance-expanding）改动，存储层必然"看起来正确"——新放行的值按定义存进字段，清白证明的信息量为零。
- **历史绿是拒收副作用（pass-by-rejection）**：k302b 之前这些 ∞ 形解析被拒→属性忽略→identity 矩阵/0s→WPT 意外 PASS。放行后真值首次流入下游（transform matrix compose 遇 `cos(inf)=NaN`、time-list 串化遇 `[inf]`），这些消费者从未处理过非有限值。存储"存得对"恰是过度放行的症状。
- **修正后的定位证据**：四臂 2×2×2 矩阵（chain2gen / yield-only / k302b-only 各 62P/3F 健康；k302b∧yield 门 31P/34F；k302b∧R5471 29P/36F；shim 七文件回退臂键级零漂移）＝毒化需 k302b 与一个时序/求值序扰动（computed_style_cache 让位点或 R5471 正交流 sizing 序）配对，shim/R5470/face 存在于全部绿臂而无辜。

## 解决方案

- 放行类修复的验收必须端到端（battery/WPT 页），不能以存储层断言替代；对共享 splitter/parser 做下游消费者普查：谁消费新放行的值形（matrix compose、time 串化、layout used value）。
- 钉测需含「此前拒收的形在放行后下游仍按规范处理」的断言，不能只断言存储正确。
- 判别臂法（单 build 定谳一维）：同基 commit 只回退一个维度（如 shim 七文件）重建＋`#[used]` 指纹门＋65 键级零漂移比对；多化身协作时用 `git merge-base --is-ancestor` 核对各臂实际所含因子，把两方局部矩阵拼成完整因子结构，可互换第二因子（yield 门/R5471）由此显形。
