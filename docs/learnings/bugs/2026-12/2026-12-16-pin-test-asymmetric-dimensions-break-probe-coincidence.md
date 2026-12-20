---
date: 2026-12-16
modules: layout,taffy-local
---

# 钉测用非对称尺寸破探针内容巧合——1em 方块掩蔽轴向混淆

## 问题

刀 k383⑰（flex 容器首基线，commit 9f29b3732）的合成基线 helper 首版把基线延伸写成
`hypothetical_inner_size.cross(direction) − padding.cross_end(direction) − border.cross_end(direction)`。
列向（column/column-reverse）臂的 `cross` 是**横轴**（宽），而基线恒为纵轴位置——列向项应为
主轴（高）分量。这个轴错在双探针页 14/14＋8/8 全绿、flex-001/003 solo 翻绿的形态下不可见，
直到 taffy-local 钉测用 10×30 矩形叶子才失败（内层基线 got 35 ≠ expected 55）。

## 根因

探针页的全部内容元素都是 `<span>`（1em×1em 方块）：宽恒等于高，交叉轴与主轴分量数值相同，
轴错被数值巧合完全掩蔽。solo 翻绿的四个键也全部是行向或方块内容形——195 页池 recon 五门
全绿同样检不出（池内列向首基线形不是方块内容就是不在本刀通道）。「测试全绿」证伪的是
**测试面覆盖到的形**，不是实现正确性本身。

## 解决

- 钉测内容刻意用**非对称尺寸**（10×30、20×10），使「取宽还是取高」成为可区分断言；
  修复为方向无关的纵轴合成 `hypothetical_inner_size.height − padding.bottom − border.bottom`
  （行向 `.height`＝交叉轴、列向 `.height`＝主轴，两臂表达式恒一）。
- 修正后按代际纪律重走：重建 bin（md5 换代）→探针复验→solo 键级复验→195 页 recon 重跑
  （gen17r2 定谳），不沿用错轴 bin 的 recon 账。
- 钉测 API 受限时（公开 `Layout` 不暴露 `first_baselines`）改断言基线对齐子项的
  `location.y`——与 WPT `data-offset-y` 同构，仍能区分新旧实现。

## 避免

- 写几何/布局探针页时，若实现可能存在轴向或维度混淆，内容元素一律用非对称尺寸；
  方块/正方内容只应用于与维度无关的断言。
- 内部函数的 `direction` 参数语义要先对坐标系核一遍（`cross(direction)` 在列向是宽不是高）；
  「基线恒为纵轴」这类跨臂不变量优先写成方向无关形式，让编译器消灭分支。
- recon 五硬门是回归门不是正确性门：它保证不劣化，不保证修复面完备；完备性由钉测的
  区分性断言承担。
