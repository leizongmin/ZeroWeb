---
date: 2026-12-22
modules: wpt-runner
---

# census 页镜像结构：90s 截断前缀的 ×2 外推与 flaky 双向差排除

## 问题描述

wptfyi-css rally 的 census 电池对每页用 `timeout 90` 截断，大页（key 数 >198 的 interpolation 页）只录得前缀，页级 F2P/P2F 账目按前缀计。刀 k38384 收账时 row-gap-interpolation 页（全页 396 键）两轮 census 各只录 198 键（PAGE-RC=1），前缀账目 F2P=95 P2F=54 与全页真实翻转的关系未知；同池 corner-shape-interpolation 页出现 75 F2P/72 P2F 的可疑双向大翻转。

## 根因分析

1. **镜像结构**：WPT interpolation 页的测试块是镜像重复的——face solo 全量运行（无超时）显示前半 198 键与后半 198 键的键串**逐字恒等**（列表切片相等验证）。引擎对同一键的断言结果是确定性的，因此 base 后半的 P/F 劈分必然等于 base 前半：全页账 = 2×前缀账，无需补跑 base 全页。
2. **base 前缀稳定性背书**：外推依赖「base 前半＝base 后半」，间接证据是 base 前缀双跑恒等（k38380 census79b2 前缀 74P/124F 与另一会话遗留的同 bin 复跑 74P/124F 逐键一致）。
3. **corner-shape 双向差＝同 bin 噪声**：该页含时钟敏感断言，同 bin ×3 复跑得 148P/330F・124P/354F・146P/332F（±25 键振幅），census 双向差（75/72）完全落入同 bin 噪声带——domain 外页面（本次 3 文件编辑 grep 零触碰 corner 码面）出现大双向差即为 flaky 信号，排除出账。

## 解决方案

- census 收账遇大页（PAGE-RC=1 且键数可疑偏小）时，先用无超时 solo 验证页键序是否镜像：`前半键串 == 后半键串` 成立则全页账 = 2×前缀账，并记录镜像证据（solo 键序 diff）。
- base 侧无需全页重跑：引擎逐键确定性 + base 前缀双跑恒等即可支撑外推；镜像结构只在 face 侧验证一次。
- 域外页面出现大 F2P/P2F 双向差时，先跑同 bin ×3 复跑测振幅带，census 差落带内判噪声排除；同时给出编辑面 grep 零触碰证明。
- k38384 实证数字：前缀口径域内净 +136，镜像外推全页口径 +218；corner-shape 75/72 双向差排除。
