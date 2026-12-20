---
date: 2026-12-19
modules: zero-engine, tests/wpt-runner
---

# 插值页进程级非确定性击穿 case 级 recon——同 bin 控制组裁决协议

## 问题描述

刀 k38347（CSS.supports 简写臂，commit a7d1284d6）legs 双臂 268 页 recon 报 P2F=57，全部集中在单页 `css/css-borders/corner-shape/corner-shape-interpolation.html`。该刀只改 `decl_supported`（CSS.supports JS 通道）的简写名分支，对 `corner-*-shape` 长手无任何代码路径接触——P2F 与刀无因果，却是 recon P2F=0 硬门的拦路红旗。

页面本身高熵：双臂任一次跑，~478 个子测中每跑只有 41–53 个稳定通过；同一 bin（md5 恒等）跨进程复跑，Pass 集逐 case 翻转 57–78 例，页级 Pass 数在 124–164 之间随机游走。失败 got 形呈 `superellipse ( infinity ) ` 与 `superellipse ( - infinity ) ` 的正负号翻转（notch=−∞、square=+∞ 在插值端点被互换）。

## 根因分析

引擎内部存在进程级非确定源：同一输入（页面 harness 只以 `corner-*-shape` 长手调 `CSS.supports`，双臂输入空间逐字节相同）在不同进程产出不同插值结果。符号翻转形指向 `HashMap` 迭代序/缓存键序影响插值取值路径（如按 iter 序选 first/last 采样端点，±∞ 在 max/min 聚合中对序敏感），属独立引擎缺陷，未在本刀修（挂后续勘形）。

对验证管道的教训：**case 级 recon join 隐含「页内子测跨进程确定」假设，非确定页直接击穿该假设**——单样本 P2F/F2P 判定在该类页上是硬币，P2F=0 硬门会被纯噪声触发。

## 解决方案：翻面裁决三件套 + VOID 豁免重 recon

1. **同 bin 控制组**：嫌疑 P2F 集生成后，同 gen bin 复跑该页 ≥2 次。真回归应在 gen bin 稳定 Fail；「复跑即 Pass」比例即翻面占比（本案 39/57=68%）。
2. **稳定集 vs 纯噪声期望**：双臂各 3 跑取「恒 P/恒 F」稳定核，算稳定 P2F 残差，与解析期望对比（单 case 双臂通过率 ~0.5、N case 页上 3+3 全分歧期望 ≈ N×1.5%；本案 478 例期望 ~7、观测 6＝纯噪声）。更强的形态是 N=11/臂「严格单侧集」（所有 gen 跑 Fail 且所有 base 跑 Pass 的 case 集）＝0。
3. **因果隔离**：核对页面 harness 全部外部调用参数是否落入嫌疑刀的触发键域（本案全为长手名、刀只查简写表）→ 双臂输入恒等 ⇒ case 差异定义性来自引擎非确定性。
4. **闭合**：recon-recover 将该页 VOID 豁免后重跑 case 级门（P2F=0 于其余 267 确定性页），net 双口径入账（VOID 剔除 +136 / 含噪 raw +143）。

裁决工件：`.acceptance/wptfyi-css/k38347/flake-adjudication/`（recon 原始 join、同 bin 复跑 Pass 集、稳定核、逐 case 直方）。两化身独立勘形收敛同判。

## 避免方式

- legs/recon 管道新增硬门前，先对页集做确定性先验抽样（同 bin 双跑 per-case 稳定性）；非确定页在 recon 白名单/豁免清单显式登记，net 双口径（剔除/含噪）并记。
- 插值类引擎代码引入跨子测共享状态（缓存、按序聚合）时优先用有序容器或显式排序键，避免迭代序进入数值结果。
