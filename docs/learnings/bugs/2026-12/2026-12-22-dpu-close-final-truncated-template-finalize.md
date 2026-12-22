---
date: 2026-12-22
modules: engine/js_dom_shim
---

# DPU template-for 截尾形在 close 终局的收口语义——语料 harness floor 切分丢尾是真实输入形态

## 问题描述

wptfyi-dom mc 残池（template-for-multiple-cases.html）88F 中 13 个
`- stream with 2 chunks` / `- stream with 4 chunks` 变体恒红，单 chunk 形
全绿。探针级 instrumentation 显示整个会话原生 pop（`pjS.pop`）全程空数组，
k476 streamTgt stash 存活到 `_p15FinishCloseS` close-final 环——旧路径对该
残余走 `flushStashS`（mock 物化臂），把已被 streamTgt 改道掏空的惰性空模板
落位入树：

- dpuTplFor 已置形（`<template…for=` 完整落在单 chunk，置位 regex 命中）→
  k329 bulk apply 二次 region 清＝已随流落位的补丁内容被空内容覆盖抹除
  （probe 终态 `<div> content</div>`，数据丢失形）；
- 旗未置形（tag 跨 chunk，regex 双 miss）→ 空模板节点残留 DOM。

## 根因

语料 harness（template-for-multiple-cases.html）chunk 切分用
`wrapped_html.substring(i*sp, (i+1)*sp)`（`sp = Math.floor(len/n)`）——
**末 chunk 恒丢尾部余数**。2/4-chunk 形的 `</template>` 尾 `>` 落弃后：

1. EOF 词法无法闭模板（eof-in-tag token 弃）→ 模板元素永不闭合；
2. 原生会话 pop（streamed finalize 信号）永不发出；
3. close-final 环成为该 stash 的唯一收口点，而旧路径语义是「mock 物化」，
   对 streamTgt 形是错误语义（内容早已随流落位，物化的空模板是惰性残壳）。

**方法论要点**：复刻语料切分逻辑的探针（`substring(i*sp,(i+1)*sp)`）会天然
复现同一个丢尾 bug——第一反应「探针 artifact」是错的，必须逐字节对照
harness 源码确认同形后才可定性为真实输入形态。

## 解决方案

close-final 环对 `cfRec.streamTgt` 残余 stash 改走 `k438TplForPatchS`
streamed finalize 分支（摘 start PI＋end 界 marker、`delete st.pendStash`、
QueueUpgrade、模板不物化）＝截尾形按「已收口」处理，与 pop 达成路径同语义。
abort 门（k387AbortReq/abortSeen，r1b）与锚死守卫（_p15AnchorDead，k476）
由该原语自带；返回假（锚死判死）落下方既有豁免/整装链保持 abort 面不扩大。

修复面验证（comm 对账）：mc 88F→75F，GONE 13 形全部是
`stream with 2/4 chunks` 截尾变体、NEW=0；残余 75F＝region end 栈式配对/
命名 end/hash 名/unclosed-element 等靶二脸（r3+ 域）。

## 避免方式

- close 残余 stash 的处置必须与 pop 达成路径同语义（同一 finalize 原语），
  不另写物化路径——两种收口点两套语义＝截尾形数据丢失。
- 带宽预估（「15 形」）先跑 comm 构成对账再写门（实际 13 形）；预估数不进
  判读门，门用对账后的面集恒等。
- 语料 harness 自身的切分 bug 是引擎的**真实输入域**：引擎必须对「EOF 截尾
  未闭合模板」给出与正常收口同语义的终局处理，而不是依赖 harness 永远产出
  良构输入。
