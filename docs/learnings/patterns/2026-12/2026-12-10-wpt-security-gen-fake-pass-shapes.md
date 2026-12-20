---
date: 2026-12-10
modules: wpt-runner, zero-engine
---

# WPT 安全 gen 生成簇的两种伪过形态与接线前置核查

## 问题描述

WPT `common/security-features` gen 生成簇（CSP/referrer-policy/mixed-content 共用
`tools/generate.py` 产物）在 runner 通道接线时，两类引擎缺面会批量产出「通过」——
账面虚高且无判据力：T6 实测 CSP gen 30P 全伪过；referrer gen 若在 Referer 机制
缺席时接线，~12k 子测试中 Category 2 面将全面伪过。

## 根因分析

形态一（worker 形态平凡通过）：gen 页按文件名前缀（worker-/sharedworker-/worklet-）
或 source_context_list 驱动 worker 内发请求。runner 无 worker 执行面时页内脚本
提前死亡，harness 记「无违规/无结果=allowed/omitted」类默认通过断言——子测试
平凡通过。T6 的 30P 即此形态。

形态二（undefined 判据失效）：判据 helper 的 expectation→可接受值映射把
`undefined` 列为合法成员。referrer-policy `test-case.sub.js` 三个 resolver 全部
含 undefined（omitted=[undefined]、origin=[origin-only, undefined]、
stripped-referrer=[stripped-full, origin-only, undefined]），断言
`assert_in_array(result.headers.referer, possible)`。若引擎在对应请求通道无
Referer 发射，`headers.referer` 恒 undefined → 所有 expectation 都通过，断言
零判据力。「无该机制」恰好落在「该机制的合法结果集」内，是接线前源码阅读无法
从端点/协议层面发现、必须核对判据 resolver 对引擎缺面的敏感性才能暴露的形态。

> 勘误（同日）：初版本例断言「engine/net 无 Referer 发射」系只 grep `.rs` 的
> 漏判——机制主体在 `js_dom_shim` JS 层（`_zwReferrerPolicyOut` 等，fetch/
> beacon/redirect 通道已有发射路径）。形态二的分析框架不变：接线前仍须逐通道
> 核对「该 face 的引擎产物是否落在 resolver 可接受集内」，缺面的具体位置
> （meta 解析/元素加载面/sidecar 投递）决定哪个子面失效。

## 解决方案

接线任何 gen 语料簇前，按序核查三层判据力：

1. **形态过滤**：文件名前缀与 source_context 类型清单对照 runner 执行面
   （worker/iframe/srcdoc），缺面形态先按名排除（`security_case_skipped`），
   不让平凡通过进账面。
2. **判据 resolver 敏感性**：读判据 helper 的 expectation→可接受值数组，检查
   `undefined`/空串等引擎缺面产物是否落在可接受集内；若在，该 face 在补齐
   引擎机制前不得接线（刀位登记挂账，如 referrer gen 的 Referer 刀⑤）。
3. **定向红转绿判据**：接线后首个样本对照「fail-before/pass-after」证据——
   引擎刀落地前用已知会真实失败的页型（如 document.py 面 `document.referrer`
   恒 `''` ∉ [.., undefined] 恒 fail）确认判据面有效。

判据 helper 与协议端点是两层独立事实：端点族 shim 正确不等于判据链有效
（分片一 shim 1:1 移植后，referrer gen 的伪过风险仍在 resolver 层）。
