---
date: 2026-12-19
modules: engine, wpt-css-grid
---

# CSSOM 写面 normalize→expand 链要求 canonical 序列化回环安全

## 问题

动态 `el.style.gridArea = "2 / 2"` 后元素落列 1（WPT css/css-grid/abspos/positioned-grid-descendants 族 offsetX 全红，静态 markup 写同一简写却正常）。修复见 commit dadedb9a2。

## 根因

CSSOM 写面是两级管线：先 `canonicalize_grid_decl` 把声明值规范化存储，后 `expand_placement_shorthand` 把 canonical 串展开为长手。该链隐含**幂等性前提**：canonical 形重解析必须得到同一组长手。`grid_area_canonical` 的尾部最小化却按 `cs == rs` 无条件塌缩，`"1 / 1"` → `"1"`；而 css-grid-1 §7.4 单值填充规则只在 start 为 `<custom-ident>` 时复制到缺省端，整数重解析得 column-start:auto——塌缩不可回环，expand 阶段丢列。静态 markup 不走该链（样式表解析直接展开简写），所以只有 CSSOM 写形可见。

## 修复与避免

端槽可弃判据统一为「弃后重解析同值」：

- 端 == 对应 start **且为 Name** → 可弃（单值填充会复制回来）；
- 端为 auto → 仅当对应 start **非 Name** 才可弃（Name start 会把缺省端复制成 start，`a / b / auto` 弃尾成 `a / b` 重解析 re 漂移成 a）；
- cs 槽镜像同理（`a / auto / a` 不得塌缩成 `a`）。

避免方式：凡是「先规范化、后按文法再展开」的写面管线，canonical 序列化必须以**回环等价**（序列化→重解析→长手集不变）为最小化判据，禁止只按值相等塌缩；为每个槽位的填充规则各钉一条回环单测。同族待决：`grid_line_pair_canonical`（grid-row/column）与 `js_dom_bridge/computed_style.rs grid_area_to_css` 独立串化路径未按此判据审计。
