---
date: 2026-12-14
modules: tests/wpt-runner, tooling
---

# recon 脚本 awk 门两重空洞：未赋值变量＋P=/F= 前缀数值强转全 0＝假绿

## 问题描述

k382 双臂 recon 的 `K382REC-CASE-DIFF` 门（逐页 case 数恒等、防 phantom）输出恒 0，
看起来全绿，实际总账 dP=+463 与 dF=−7 严重不对称（页级 case 数若恒等，dP+dF 必须为 0）。
门存在期间对真实的 456-case 页级漂移零检出。

## 根因分析

两重 bug 叠加，都会让 `awk` 比较退化为恒 `0 == 0` 假阳：

1. **未赋值变量**：`awk '{split(b,a,"+"); split(g,c,"+"); …}'` 中 `b`/`g` 从未赋值，
   想比较的 join 输出列 `$2`/`$3` 根本没被读取；`split("", a)` 得空数组，数值化全 0。
2. **键行前缀毒化数值强转**：修掉第一重后仍恒 0——键行形如 `P=0+F=7`，
   `split` 后 `"P=0"`、`"F=7"` 是非数字开头字符串，awk 数值上下文强制转 0，
   `0 != 0` 永假。sum 段有 `sub("P=","",p)` 清前缀，case-diff 段漏抄，两段不一致。

## 解决方案

先剥前缀再比较；写门后必须做一次「总账恒等式」自检交叉验证门是否真的在工作：

```awk
awk '{split($2,a,"+"); split($3,c,"+"); bp=a[1]; bf=a[2]; gp=c[1]; gf=c[2];
  sub("P=","",bp); sub("F=","",bf); sub("P=","",gp); sub("F=","",gf);
  if (bp+bf != gp+gf) print $1, bp"+"bf, gp"+"gf}'
```

配套防线（k382 实证有效）：

- **算术自检揭空洞门**：case-diff=0 与「总账 dP+dF≠0」逻辑不相容，直接手工
  键级差分（同样剥前缀）定位漂移页——本例 223 页仅 1 页
  `width-interpolation.html B:0+0/G:456+0`（90s 守卫超时 flake，非面效应）。
- **门修复须留版本证据链**：v1（原 bug 输出）、v2（半修仍空洞）、v3（真门
  CASE-DIFF=1 恰漂移页）三份 log 存档，避免用「修好后的绿」冒充「当时跑的绿」。
- **判别探针环境要对齐配方**：探针页复核时 runner 必须从 repo 根 cwd 跑
  （legs 脚本同款）；从 `.acceptance` 子目录跑会得到
  `testharness.js No such file` 的探针自身工件形（4 探针全同形假证据，VOID），
  对齐后双 bin 4/4 复现 456P/0F 才钉死 flake 归因。

## 适用范围

任何解析 `P=x`/`F=y`/`RC=z` 形 LEG 行的 recon/battery 差分门（CSS 与 dom 两流
脚本同款模式）；以及一切「join 之后 awk 分列比较」的 shell 门——先 grep 断言
awk 程序真的引用了目标列、数值比较前先 strip 非数字前缀。
