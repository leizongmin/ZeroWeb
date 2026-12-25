---
date: 2026-12-25
modules: tests/wpt-runner, crates/engine
---

# 失败面归因先核语料谱系——wc 池最大脸 18F 实为上游测试笔误

## 问题描述

刀 k544 开工勘形把 `template-for-multiple-cases.html` 的 18F 定为 wc 套件最大单一根因（"Unclosed element in template content with only start"，期望 `<span>New content</span>`、实得 `<span>New</span>`），按实现缺口规划了 spec 勘形＋修法。读 WICG declarative-partial-updates explainer 与 whatwg/html#13389 diff 逐 token 推演后，spec 行为恰是我方输出 `<span>New</span>`——推演与期望矛盾后才发现上游 master 已把期望改为 `<span>New</span>`（笔误修正 commit cd9b3c151，2026-12-22）：**18F 不是实现缺口，是语料过期**。

同池 `template-for-namespace.html` 的 CDATA 断言（1 个 comment 子节点）也属上游 12-11 中间设计（f9972ee0b），12-15 随 #13389 合并改为标准 bogus-comment 拆分（2 子节点）——我方 k533 `TemplateCdataComment` tokenizer 扩展正是对 12-11 中间设计的实现，刷新语料后该脸由 P 转 F，暴露的是引擎落后 spec 而非新 bug。

## 根因分析

1. **语料是混合修订的活快照**：wpt-data gitignore、无逐文件修订登记；template-for 目录系某轮 ad-hoc 抓取（对 12-11 上游），与 pin 31597693（2026-08-12）和上游 master 三者互不同步。失败面勘形默认「语料即契约」，未把「语料文件本身可能已过时」列入归因分支。
2. **年轻规范区测试高发自迭代**：template-for 测试由 spec 作者随实现演进反复改期望（创建 2026-08-19，4 个月内 18 个 commit、含两笔期望修正）。这类池的 F 面有先验概率是上游测试修正未同步。
3. **推演矛盾是语料疑点的最强信号**：当「spec 逐 token 推演＝我方行为≠测试期望」时，优先疑测试而不是疑 spec 理解——本次正是该信号导向 cd9b3c151。

## 解决方案

- 失败面勘形第一步固定加「语料谱系核对」：对目标页 `raw.githubusercontent.com/web-platform-tests/wpt/master/<path>` 拉 master 版本与语料 diff（注意 wpt-data 顶层目录 shadow-dom/custom-elements 不在 `html/semantics/` 下，前缀用错会假 404）。DIFF 则逐 hunk 定性：上游修正（采信刷新＋ledger 记 commit）vs 上游功能新增（扩分母另列）。
- 404 不是「上游删除」定论：先核路径前缀与目录实况（`contents API` 对目录列表），排除抓取路径错误。
- 刷新采信的记账口径：期望修正且子测试集不变→分母不变净计迁移；文件删除→分母同步收缩；上游功能新增子测试→如实计新 F，不回避负向。

## 如何避免

- 对每个新开的失败面刀，把「corpus vs upstream master diff」作为与「读 spec、写探针」并列的第一步；young-spec 池（explainer/PR 迭代期）提高排查优先级。
- k533 `TemplateCdataComment`（12-11 中间设计）与 #13389（12-15 定稿）的分歧已由刷新后的 namespace.html 1F 持位暴露；引擎对齐（template content namespace 门）单独立刀前，该脸在账上保持可见。
