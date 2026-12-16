---
date: 2026-12-16
modules: engine
---

# splice 提升子节点的陈旧 parentNode 在 serialize→reparse 回环中重 tokenize

## 问题

sanitizer `replaceWithChildrenElements`（unwrap/解包）语料 3F＋同机制红利 2F（刀k398）：
`setHTMLUnsafe('<script><b>x</b></script>', {replaceWithChildrenElements:['script']})`
期望文本节点 `x`，实测得到真 `<b>` 元素（`got B expected Text`）。textarea 同管线却通过。

## 根因

mock 域数组 splice 只移动数组成员，**不更新被提升子节点的 `.parentNode`**。提升后
`.parentNode` 仍指向已移除的 script/style（陈旧父）。本引擎字符串面材料化策略是
filter → serialize → **重解析**回环；`_zwMSerialize` 文本臂按 `parentNode.localName`
查 `_ZW_RAWTEXT_TAGS`（script/style/xmp/iframe/noembed/noframes/plaintext）决定
literal 直出还是转义——命中陈旧 rawtext 父＝literal 输出 `<b>x</b>`，重解析把它
重新 tokenize 成真元素。textarea ∉ rawtext 集，陈旧父也走转义，故对照组自洽通过。

三个排查要点：
1. 失败形（final tree 出现 B）与「解析侧没做 RAWTEXT」假说观测同形——先核解析侧
   （html5ever tokenizer 态在位）再定位到序列化回环，否则会修错层。
2. 该 bug 只在「unwrap 的元素 ∈ 序列化器的父敏感转义集」时显影；普通元素 unwrap
   （span→p）陈旧父与真父转义结果相同，静默无害——写 splice 时不会想到要 reparent。
3. 同类判定点：`noscript` 条件 raw 臂读的是文本节点自身印记（`__zwTreeScripting`），
   不受 reparent 影响；修 reparent 时勿误伤。

## 解决方案

unwrap splice 臂把提升子 reparent 到 kids 数组属主（`_zwSanFilterList` 加 owner 参，
递归臂传元素自身、template contents 臂传 content、顶层调用传 builder 容器 mock），
经 `globalThis._zwK91Set` 写（跨 part 单元词法不可见，globalThis 暴露是既有供给先例）。
owner 缺席保持旧行为零扰。任何「数组 splice 提升子节点＋后续按 parentNode 判行为」
的组合都要在同一处补 reparent；直装面（无 serialize 回环）也要补——后续 innerHTML
读面序列化同样按父判定。
