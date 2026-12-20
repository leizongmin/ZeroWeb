---
date: 2026-12-06
modules: engine, wpt-runner
---

# shim 缺全局接口＝引用页在首个引用点整页全灭的勘形指纹

## 问题描述

WPT testharness 页对 CSSOM 接口全局（如 `CSSRule.IMPORT_RULE`）的引用，在 runner shim 缺该全局时以 `ReferenceError` 使该案断言链中止——但**同一案前面的断言若不引用该全局则照常通过**。刀k308 @import 页勘形三轮误判为「条目链没通」：`cssRules.length` 断言全过（不引用 CSSRule）、后续 `rule.type === CSSRule.IMPORT_RULE` 全挂，症状形是「条目在但断言不认」，实际是「断言执行即 ReferenceError」。

## 根因分析

- shim 各 CSS 规则物化点直写数字 `type`（注释里写「// CSSRule.IMPORT_RULE」形），接口常量全局从缺；引用它的上游页在 shim 里没有对应物化点。
- ReferenceError 的报错文本进了 harness 的 fail message，但逐案 message 需要专门捞取——按「机制假设→改机制→复跑」循环修三轮，都不在真根因层。
- 定谳手段：诊断探针页逐案打印 `message` 原文（或读 JSON 通道的 message 字段），`CSSRule is not defined` 直指缺全局而非语义不匹配。

## 解决方案与避免方式

1. **勘形顺序**：WPT 页 fail 的第一手证据永远是 fail message 原文（JSON 通道或探针 dump expected/got），先分拣「异常崩溃形（ReferenceError/TypeError）」与「值不匹配形」两类——崩溃形修机制层必空转。
2. **接口面完整性**：给 shim 物化某个接口（CSSImportRule 等）时，同时核对其接口常量全局（CSSRule.STYLE_RULE 等 19 项）与 `instanceof` 可达性；上游语料大量使用 `CSSRule.*` 常量，缺全局的波及面是「所有引用页在首个引用点全灭」，不是局部断言失败。
3. **零回退判据**：新增全局只可能把 ReferenceError 红翻绿或持平（原本引用即红），可据此免回归论证；但 `typeof CSSRule !== 'undefined'` 分支页行为会改变（走 else 分支），极低风险存在。
4. **伴生信号**：页级伪案（harness 记 1 个页名案 Fail）＝页面早期崩的标记；补齐接口面后案基暴涨（1→34 案）不是回归——recon 判读时 cases delta 先查页级伪案历史，再定 F2P/P2F 口径（刀k308 cond 腿实例）。
