---
date: 2026-12-22
modules: engine
---

# TT 违规 originalPolicy 必须传被查政策原文，空串 defeats sample 门

## 问题描述

part15 options 审定臂（`__zwPosVetParserOptions`）派发 TT 违规时 originalPolicy 传 `''`：sample opt-in 门（CSP3 §6.7.2，政策文本含 `'report-sample'` 才携带 sample）因空文本无 token 而**恒清空 sample**，且事件的 originalPolicy 字段本身也恒空——两个面同时错。

## 根因分析

刀k385 时期该臂以最小占位形派发（`__zwTtViolation(sinkName, '', '', 'enforce')`），彼时 sample 恒携带、'' 无副作用；刀rpvpos 引入 sample 门后，门读的正是第 3 参（originalPolicy），占位空串语义从「无所谓」变成「永远无 opt-in」。其他 sink 面均传 `_zwTtParseCsp().enforcePolicy` 原文，唯 options 臂是例外。

## 解决方案

传 `globalThis.__zwTtCspState().enforcePolicy`（enforce 臂）/`.roPolicy`（report 臂）。取证方法可复用：假说「门失效」被两级探针证伪——①同参直调 `__zwTtViolation` 放行（门＋政策文本无恙）；②给 `__zwTtViolation` 套记录壳捕获实参，暴露修正首改的参数错位（`(sink,'','',policy,'enforce')` 五参形，disposition 被政策文本顶掉）。改派发参数前先数清 `_zwTtViolation` 签名位（sink, sample, originalPolicy, disposition, directive, blockedURI, srcOverride, posAdj），保留旧 `''` 再插入即错位。
