---
date: 2026-12-20
modules: layout-engine,testing
---

# 从 ref 页反推 Chromium 数值契约前必须先验证本引擎对 ref 机制的渲染假设

## 问题描述

vertical-rl float 定位刀⑪（ortho-htb-alongside-vrl-floats 家族）推进时，上一轮
从 006-ref 页的 CSS 结构（`html { height: 100% }`＋`body { height: calc(100% - 16px) }`）
反推出「Chromium 将 75% float 渲染为 75%×584=438」的数值契约，并按此实现 % 高解析。
随后全族 A/B diff 不降反升 16..28%，定位链修正陷入多轮排除。

## 根因分析

该契约是虚构的，两层假设都未验证：

1. ref PNG 由本引擎渲染（自源 corpus，见 R-k503）。ref 页依赖的表格 `%` 高
   机制在本引擎塌缩为内容行高——ref PNG 里根本不存在 438px 的色块，所谓
   「ref 期望」从未被渲染出来。
2. test 页 html/body 均无 height（indefinite 链）。CSS2 §10.5 下 CB 高 auto 时
   % 高 indefinite，Chromium 渲染内容高而非 used-height 分数——584 基解析本身
   就不是该家族的规范行为。

「ref 文件写了什么结构」≠「ref PNG 画了什么」≠「Chromium 会怎么画」。把第
一段当成后两段使用，契约值和验收标准同时失真，且 A/B 红绿会被误读为实现回
归而非前提错误。

## 解决方案

- 刀⑪b 据此收域：% 解析加 definite 链门（仅 style height 显式链写入），
  indefinite 链维持 taffy 现值并以钉测锚定（rk520f）；584 契约只在 definite
  链形（与 ref 页同构）下成立。
- 避免方式：从 ref 页推导数值契约前，先做两步验证——①用本引擎渲 ref 页并
  做 PNG 像素测量（色块 bbox），确认「期望画面」真实存在于 ref PNG 中；
  ②确认 test 页的关键特性（此处 CB 高的 definite/indefinite）与推导所用
  规则的适用前提一致。ref 页机制超出引擎现有能力时，其 PNG 只能证明
  「本引擎渲不出」，不能证明任何 Chromium 契约。

相关：[自源 reftest 争议语义定谳](../../patterns/2026-11/2026-11-08-self-source-ref-page-semantics-equal-zw-implementation.md)
（ref 页语义＝ZW 同路径实现——本条是其在数值契约推导方向的反面陷阱）。
