---
date: 2026-12-06
modules: zero-wpt-runner,style-system,testing
---

# 因子矩阵×判别电池定谳放行类毒化——k302b「必要载体∧零收益」仲裁与 solo/battery 同谱校验

## 问题描述

k302b（style-system EOF split 放行 ∞ 形）入库后电池臂塌页（gen2c 31P/34F）。排查三段：①bisect 四臂 solo 矩阵得「毒化需 k302b×yield 配对」；②chain2d 清脸电池（k302b+R5471、无 yield）仍塌 29P/36F——中间曾误读为「k302b 单独在全量跑批即毒、solo 探针有盲区」；③080c25a7 系 merge-base 因子普查＋chain2e 判别电池（R5471-alone 缺席单元格）证实配对结构且预测命中：**毒化充要＝k302b ∧ {让位 yield 门 ∨ R5471 正交流序}，第二因子二元可互换**。中间态误读的根源：gen2d 并非「k302b 单独」而是「k302b+R5471」；且 solo/battery 同谱有直接实证——gen2c solo 探针 31P/34F 与 battery 恒等、probe-k302d solo 34F 恒等、nok302b 两臂 solo 62P/3F 恒等（有毒臂 solo 复现塌页，盲区机制不成立）。

## 根因分析

- 归因要走因子分解而非单点臂读数拼故事：`git merge-base --is-ancestor` 逐因子核各臂实际所载（k✓y✗R✗ 等），diff 臂间提交区间限定增量因子集——「哪臂缺什么」靠 git 祖先关系实证。
- 跨臂混排 solo/battery 证据前应先在同测臂上核同谱成立；成立则 solo 臂读数有效（k302b-only×battery 单元格未跑可由同谱推断，且该单元格无操作价值）。
- 「无辜 carrier」不是留库理由：k302b 是毒化必要载体且零电池收益（solo 62P/3F 与 chain2gen 键级恒等）＋直靶收益（supports 1F）未获电池实证 ⇒ 必要载体∧零收益＝回退。放行类修复的存储层清白也是假无辜（姊妹篇 [放行类修复的存储层清白＝假无辜证据](2026-12-06-over-acceptance-storage-clean-false-innocence.md)）。

## 解决方案与避免方式

- 电池红归因标准流程：因子普查（祖先关系+diff 区间）→ 可证伪预测（缺席单元格应健康）→ 判别电池实跑该单元格（chain2e 即 R5471-alone）→ 键级 recon 双 cv 对（b0 对＋对上一健康臂 delta 对）收账。
- 留弃仲裁认伤害域证据级：毒化显现在 battery 域，keep/abort 需 battery 级判别臂；中间态激进推读（「单独即毒」「盲区」）先对照臂因子表核「该臂到底载了什么」再定名。
- 未来重落 k302b 类放行刀的准入：下游消费者普查（matrix compose/time 串化/used value）＋时序扰动配对共测（yield 门或 layout 重排任一在飞即塌）。
