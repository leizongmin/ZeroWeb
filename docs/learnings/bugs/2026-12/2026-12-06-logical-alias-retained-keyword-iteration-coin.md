---
date: 2026-12-06
modules: style-system,engine
---

# 逻辑别名 revert-* 保留关键字按胜者 map 迭代序覆写物理槽＝per-render 硬币

## 问题

`css/css-cascade/revert-layer-003.html` 跨窗 flake：同 bin 24 跑 20 失败，结果域 `{w:100,784}×{h:100,0}` 四组合全出现（独立 per-property 硬币，joint≈乘积）；同进程孪生页两连渲染翻面现行。k312 bisect14 曾以「per-render 硬币 ~55%」立案未决。

## 根因

三层叠加，缺一层都不成币：

1. **`all` 展开造逻辑孪生**（cascade.rs）：`all: revert-layer` 对 known_properties 全集（含 `inline-size`/`block-size` 等逻辑别名名）推同 order 虚拟声明。
2. **截止无更低声明 → 关键字保留**：slow path 里 width 命中 L1 Concrete 胜者入 result；inline-size 下方无声明，revert-layer 关键字原样入 result（R2386 lone-revert-layer 语义）。
3. **inheritance 关键字臂即时 apply**：主循环 `for (property, value) in cascaded` 按 **HashMap 实例迭代序**（std RandomState per-thread 递增计数器，每实例新种子）遍历。`width:100px`（Concrete 臂）写 `style.width=100px`；`inline-size:revert-layer`（RevertLayer 臂 ≈unset）→ `apply_initial_value("inline-size")` → `logical_alias_physical_slot` 映射回物理 width 槽写 auto → **覆写**。迭代序定生死＝每渲染掷币。

关键结构缺口：R4448 延迟 + R4449 CascadeOrder 别名消解只覆盖 `Concrete` 值臂，关键字臂（Initial/Unset/Revert/RevertLayer）全部即时 apply——逻辑别名的 CSS-wide 关键字从不参与别名竞争。

熵载体辨析：RandomState 种子是 per-thread **递增**计数器，不是 per-process 固定值——所以同进程两连渲染必然翻面（twin 页判别），而单跑 N=24 只能看到 per-process 分布。

## 解决

cascade.rs slow path 插入臂（R5991）：`winner.is_none() && is_css_wide_keyword(w.value)`（关键字保留形，区别于显式 unset 声明经 winner=Some 胜出的形）＋逻辑别名属性（复用 inheritance `is_logical_property_name` 改 pub(crate)）→ 跳过 result/winner_orders/kw_subst 三插。语义即规范 css-cascade-5 §revert-layer「as if the property was not declared」；非继承属性缺席 ≡ initial，故无物理胜者时行为不变，有物理 Concrete 胜者时物理存活。

## 判别方法（复用价值）

冻结 bin 翻面类 flake 三件套顺序：

1. N≥24 单跑拿分布与**结果域**——结果域里缺某个形（本例：恒无 w=200）可证伪整个分支（「200px 与虚拟关键字竞争」被排除，币在截止环节）。
2. 同构 ablation 页（去掉可疑属性）确定域：无 `all:revert-layer` 仍翻＝通用管线；12/12 确定＝锁定消费链。
3. **同进程孪生页**（字节同构两份，一进程连渲染）：恒一致＝per-process 状态；翻面＝per-render 熵。此实验把嫌疑从「进程种子」收窄到「实例迭代序」，是静态排尽后的决定性一跳。

注意 layout-dump 探针页必须带 `<link rel="match">`（wpt_file_loader 跳过非 reftest 文件），否则 0 case 全空样本。

## 避免

- 给逻辑别名属性写 apply/消解臂时，CSS-wide 关键字路径与 Concrete 路径必须同构处理（R4448/R4449 修复时只顾及了 Concrete）。
- `all` 展开使「逻辑×物理孪生共存」成为任何 revert/unset 页的常态，别名竞争缺口从潜伏变成必经路径。
- 排查渲染翻面先验证「跨渲染什么状态会变」：per-thread RandomState 计数器意味着进程内第 N 个 map 实例的种子每次渲染都不同，纯确定性代码也能产出 per-render 硬币。
