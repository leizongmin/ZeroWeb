---
date: 2026-12-01
modules: engine, tests/wpt-runner
---

# 关键帧空值声明幽灵键挡 underlying fill——interpolation-testcommon 中性块的 `from:''` 实际发射 `from {prop:;}`

## 问题

css/css-sizing/animation/aspect-ratio-interpolation.html 中性关键帧块（`from: ''` → `to: '2 / 1'`）3F：at(-0.5) got `0.5 / 1`（underlying 回显）、at(0.5)/at(1.5) got `2 / 1`（翻 to）。静态链逐环核过全通（幂律插值臂、register_keyframes 合成点、resolve_implicit_boundaries 双头 fill、gCS 串化臂），手写探针复刻同形全绿——页面上下文里 fill 就是不生效。

## 根因

interpolation-testcommon.js 的中性标记判定是 `keyframe === neutralKeyframe`（对象恒等），而语料页面写 `from: ''`——**本仓副本没有任何 `'' → neutralKeyframe` 的转换**，`'' === {}` 恒 false。于是 CSS Animations 车道实际发射的规则是：

```
@keyframes animation0 {from {aspect-ratio:;}to {aspect-ratio:2 / 1;}}
```

`aspect-ratio:;` 是**空值声明**。浏览器按 css-syntax-3 §5.4.1（空值不过属性文法）＋css-cascade-4 §invalid 弃之 → 0% 帧无该属性 → 缺失关键帧回退 underlying（css-animations-1 §keyframes）→ 插值正常。我们的 ingest 保留 `("aspect-ratio", "")` 占住 0% 帧，`resolve_implicit_boundaries` 的 `contains_key` 门误判「已声明」跳过 fill → `from=""` 走离散路径：t<0.5 空串跳过＝underlying 回显，t≥0.5 翻 to。

**勘形陷阱**：at=0/at=1 两键「碰巧」期望值与坏路径输出一致（0.5/1 与 2/1），形成掩护性 Pass；而 JS 层差分（语法 packed/spaced、设值序、textContent 累积、detached gCS、CSS.supports、expected 先读、模板结构、五活动画、byte 级流程克隆）11 轮全部无法复现——因为复刻脚本自己写的规则永远没有空值声明。转机是引擎侧临时 eprintln 探针 bin：harness 臂 `fill-entry keys0=["aspect-ratio"]`（幽灵键、`seg from=""`）vs 复刻臂 `keys0=[]`（fill 插入 0.5 / 1），一轮定位。

## 解决

`block_to_points`（engine animation.rs）ingest 处加空值声明过滤，与既有 `!important` 过滤同站：

```rust
.filter(|d| !d.value.trim().is_empty())
```

丢弃后该属性落「缺失关键帧 = underlying」语义（与显式空块 `from {}` 同路，R5018 fill 门承接）。钉测 `test_block_to_points_drops_empty_value_declarations`。solo 249/249 全绿，同树双臂电池 F2P=3/P2F=0。

## 避免方式

- **差分复刻全绿＝反证差异在引擎内部**。JS 层穷举不中时立即切引擎侧临时 dbg 印点（临时 eprintln → 专用 bin → 双臂日志 diff），不要继续加码 JS 探针——外部行为等价时，差异只能在引擎的中间状态里。
- 中性关键帧勘形先核 harness 实际发射的规则文本（`from {prop:;}` 空值形），别按注释里的 `isNeutralKeyframe` 语义脑补。
- ingest 侧「键存在即已声明」的门要与解析侧约定对齐：解析侧保留空值占键的任何路径都会击穿这类门。
