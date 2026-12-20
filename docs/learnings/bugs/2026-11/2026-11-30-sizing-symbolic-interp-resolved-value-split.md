---
date: 2026-11-30
modules: engine, style-system
---

# sizing 符号插值串化：gCS resolved-value 二分与符号基判序

## 问题描述

刀 k184 目标页族（css-values `interpolate-size-{min,max}-{width,height}-composition/-interpolation`，~100 案 30P/70F）期望 gCS 返回 `calc-size(...)` 符号串，而此前引擎只有 k183 的 width/height 组合通道（输出 used px）。min/max 页全靠 override 通道离散凑过部分臂，符号对连续臂全 Fail。直接把 k183 的 px 折叠通道搬到 min/max 会假绿不落地——页期望根本不是 px。

## 根因分析

两层根因，缺一不可：

1. **cssom-1 resolved-value 二分**：gCS 的 width/height 在 §resolved-value 特例集内（返回 used px），min/max-width/height **不在**——返回计算值（声明形保真）。所以 k183 页族期望 px、k184 页族期望符号串，全部区别源于这一个规范二分。任何 min/max 刀必须走「计算值直出」通道而非 used-px 折叠。
2. **符号基判序陷阱**：`is_plain_lp_form` 的受理域**含 `calc-size(` 前缀**（line ~2038）。符号基提取若先判 plain 再判 calc-size 形，calc-size 分支恒不可达——表现为 k183 既有 pin 变「连续假插值」（got=px 域产物）。正确次序：先 `is_calc_size_form` 拆基，再 plain。

另有一个规范细节：裸 `auto` **不入** interpolate-size 关键字插值域（恒离散），与裸 `min-content/max-content/fit-content/stretch`（BareIntrinsic，视同 `calc-size(kw, size)` 可与同基符号对连续）不同。四态侧型代数（Plain / Sym(basis) / BareIntrinsic / BareAuto）的兼容矩阵由此而来：any BareAuto→离散；Plain⊕非 BareAuto→连续；同基 Sym⊕Sym / Sym⊕同基 BareIntrinsic→连续；异基 Sym→离散。

## 解决方案

- apply 层：min/max calc-size 写面捕获进 typed 槽（六槽齐），gCS 计算值 echo 保形。
- 串化层：`serialize_sizing_symbolic_pair` 四臂串化（连续 sym⊕sym / from 项序 / 插值页常量项序 / 离散端点静态形 px 前置）；钳分支按四态代数分域（allow-keywords 才入）。
- 布局侧零改动可先验证串化正确性：钉测直接走串化函数，不依赖布局求值（k184 六 pin 全纯串代数）。
- 回归自检：改判序后必须复跑**上一代** pin（k183 三 pin）——判序错误的第一症状是旧 pin 从离散变连续，而非新 pin 变红。

块轴镜像附带教训：裸 fit-content 块轴原存 MaxContent 别名，gCS 回显歧义；镜像改存 FitContent 前先对四个消费桶（content_kw/converter/tree.rs/intrinsic_sizing）做等价性审计，确认唯一缺口后补门——分桶审计让「布局等价」从断言变成证据链。

## 电池 REDLINE 追修（同日二轮）

battery REDLINE（css-values P2F=163）三家族追修实证：

1. **add 组合域 vs replace 插值域判据必须分域**。裸 intrinsic ⊕ plain length 在 composition-add 面（underlying 在场、端点已预合成）是离散跳变（<0.5→from / ≥0.5→to——height-composition 页 b1 got 50px/250px 实证），在 replace 插值面（无 underlying）是连续符号形（interpolation 页 exp `calc-size(fit-content, 3px + size * 0.7)`）。一套 compatible 矩阵判两域必错半边；离散判据挂在组合失败形（rw 标志）而非端点类型。
2. **auto 基在两域语义相反**。min/max 串化域 auto 是合法符号基（`calc-size(auto, Npx + size * t)` 连续）；width/height fold 域 BareAuto 恒离散（W-T3 页锚 underlying ignored）。parse 层 auto→Sym("auto") 只放 min/max 串化域，fold 域不动——域分治优于全域统一。
3. **串化函数对≠页面绿**：registry 捕获端（transition register 的 kw_slot 只覆盖 width/height）与登记门（strict 不可插对拒登记，fold_domain 仅 width/height）任一断链，页面 got 全回落 override 静态。判「函数层 vs 链路层」先跑直呼钉测（纯串代数无布局），再沿 capture→register→query→serialize 链静态走查断点。
4. **探针考古的拐点**：clamp 分支打印正确但页面 got 连续 ⇒ 打印变量与实际消费值不同源。果断停考古，改给 fold 入口（消费核）加探针——入口输入形（原始对+raw eased）直接暴露绕过钳的调用链。

debug 探针信条：单一调用点的探针只能证「该点跑过」；跨通道页面（CSSA/WAAPI/transition 三 lane 各自链）必须按 lane 分计数（uniq -c）再对页面 got 逐臂对账，否则计数巧合会伪造自洽。

## 电池 REDLINE 追修二轮（同日三轮）：端点捕获层解析损失

追修一轮后 b2 电池 css-values 仍 P2F=89。三类根因同一母题——**端点在捕获层已损失语义，事后字符串判型必然误判**：

1. **捕获层解析损失**：min/max CT 端点经共享串化器捕获，Stretch 槽塌 "0px"（kw_slot 的 k180 修订正是为此——但只覆盖 width/height）。捕获后 `max-content→stretch` 与真 `fit-content→10px` 同为 (Sym, Plain) 形——串化层**原理上不可分辨**，只能读捕获前 `ComputedStyle` 字段（LengthValue 变体 ∈ {Auto, MinContent, MaxContent, Stretch, FitContent}）判关键字性。教训：字符串判型函数的一切输入形变必须在捕获点审计——capture 丢掉的语义，下游任何判型都捡不回来。
2. **discrete 条目不得入 pair 连续串化域**：登记 discrete 的条目被 pair query 返回后，消费端会按连续对串化（捕获串 "0px" 伪装成数值端点）。离散翻转的正确消费面是 override echo（捕获串恰与 harness 端点解析形恒等——harness 把 'stretch' 解析成 "0px" 比较）。discrete ⇔ strict/fold/symbolic 三域全外时语义才纯，此前 strict 拒收误标 discrete 的「登记即摘」病理与该门同源。
3. **串化字面 echo ≠ override 解析形**：none 涉入对（stretch→none）串化层返回字面 "stretch"，而 override/默认 keyframe 应用返回解析形 "0px"（harness 期望侧同为解析形）。lane 间值源分歧必须逐 lane 对账（CSA 3 臂实证），不能用「echo=字面」一刀切。
4. **插值页期望矩阵**（replace 域、无 underlying）：唯 px↔关键字、同基符号对连续；kw⊕kw（含 auto⊕kw）、none 涉入对全离散。与 composition-add 面（端点预合成 px、Plain⊕BareIntrinsic 离散）判据相反——**同一对端点在两域的连续/离散判定可以相反**，分域判据是唯一正解。

验证配方：修复后先 8 页 solo 探针（新 bin、直呼 runner `testharness-css-values --json css/...`）对 b1 同页账跑 P2F 差分（分钟级），全绿再发全语料腿——避免整腿重跑的迭代成本。solo JSON 页键是 `css/.../*.html` 全路径，对账脚本键形先核对再写。
