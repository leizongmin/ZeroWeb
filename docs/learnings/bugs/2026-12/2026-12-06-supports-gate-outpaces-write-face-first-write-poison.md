---
date: 2026-12-06
modules: style-system,engine,css-parser
---

# supports 门放行先于写面就绪＝病态值首次真写入毒化（k303 time EOF 臂 33 键 P2F 教训）

## 问题

刀 k303 的 time 列表臂给 `parse_time_list` 族与 supports 两个 helper 接 `balance_eof_parens`（EOF 括号容错）。solo 探针全净：style-system validate/apply 双站对 EOF 形返回 `[inf]`、rlib 直链探针 `parse_animation_duration` 返回 `Time(inf, S)`、纯 time／width 咨询前置／scale／inf-duration 前置探针页双臂全绿。但 chain3 全量电池 css-values 33 键 P2F，nan computed 页 62P/3F → 31P/34F 净损 31。

## 根因

WPT helper `computed-testcommon.js` 的 `testComputedValue*` 结构是 `CSS.supports(prop, v)` 先行 + `style[prop]=''` 先清再写。b0 的 supports 拒是保护性现状：病态值在 supports 门抛出，连写都不发生。放行 supports 后，EOF 形在测试页上**首次真写入**，engine CSSOM 写面 eval/conversion 层存下病态值（style-system parse/apply 层已被 rlib 直链探针证明正确——毒化在写面存储位点，k304 定位），后续同页 animatable gCS 走动画覆盖栈 NaN 级联，放大到 rotate/scale/translate/transition-delay 共 33 键。probe 矩阵（EOF 形写入前置 + canary 回读是唯一毒臂）逐站排除定谳。

## 解决

supports 放行必须与写面能力同步：写面未接 EOF 补全 + 病态值 censor 前，supports 保持拒。整臂撤收（4 文件回退到基线字节恒等），钉测锁撤收态契约（EOF 形 style-system 双站拒、balanced 形通）。整臂修复（写面定位 + censor + supports 复纳）挂账 k304。

## 避免方式

- 刀「放行/容错」类通道时，先确认该通道的拒收是否是某个下游写面的唯一防线：helper 先清再写模式意味着 supports 拒 = 零写入，放行 = 首次真写入。
- solo 探针只测「读」不能证「写」安全；写面验收需要真写入路径探针（病态形写入前置 + canary 回读）。
- parse 层清白 + 写面层存毒是本条与「放行类修复的存储层清白 = 假无辜」（2026-12-06-over-acceptance-storage-clean-false-innocence）的互补镜像：那条说存储干净不能证明无辜，这条说 parse 干净更不能——毒在写面。
