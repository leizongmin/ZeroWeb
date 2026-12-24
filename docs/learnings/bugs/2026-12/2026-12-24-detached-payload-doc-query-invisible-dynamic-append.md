---
date: 2026-12-24
modules: engine
---

# detached 载荷文档动态 append 元素对所有查询面恒不可见——children 树游走是唯一可达扫描形

## 问题描述

data:/blob: 载荷帧文档（`_zwFinishIframeEntry` 同步 finish 形，无 host 帧印桥）里，子帧脚本 `document.getElementsByTagName('head')[0].appendChild(meta)` 成功后，`document.getElementsByTagName('meta')` 与 `document.querySelectorAll('meta')` 恒返 0；`head.children` 枚举可见 2 个子（SCRIPT + meta）。动态 append 的 IMG 同样不可见（`getElementsByTagName('img').length` 只含 parser img）。依赖查询面做元素扫描的臂（如 img settle 的 meta CSP 政策扫描）在载荷文档里静默失效——`img-src-self-unique-origin.html` 页级 Timeout，SPV 永不派发。

## 根因分析

shim 双树架构下查询面（getElementsByTagName/querySelectorAll）经 host 子树查询索引（parser 时快照/注册）解析；detached 载荷文档的 mutation hook 不挂（六十七已知面），动态 append 的客户端 MEl 元素不入该索引。`children`/`childNodes` 是客户端树直接枚举，不经 host 索引，故动态元素可见。两族可达面分裂：parser 元素（查询+枚举都可达）与动态 append 元素（仅枚举可达）。探针实证（zzprobe 形，事实嵌 assert message）：`headKids=2,qsaMeta=0,imgsNow=1` 同页并存。

## 解决方案

需要扫树的自包含臂不得只走查询面。模式：查询面为主（顶页正常文档零新增面），零命中时落 `children` 树游走补扫，深/节点双上限（如 24/16）防病态树。元素属性读值加 property 回落（`meta.httpEquiv`/`meta.content` property 赋形页面——getAttribute 未反射时兜住，property 本是 content attribute 的 spec 反射面）。落地见 `crates/engine/src/js_dom_shim/part04.js` `__zwInhImgSettleEl` meta 扫描臂（刀xo-metaspv）。

关联判例：六十七「mutation hook 于 detached 树不挂」（动态内容臂需显式 sweep 同族）；R333 桶归因（live 集合 pending 子的作用域限定——顶页动态面走 pending 机制，detached 载荷无此机制）。
