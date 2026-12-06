# 刀 k234：gethtml-serialization 余 2F 清翻——声明式序列化双缺口三修

- 日期：2026-12-07
- 语料：`shadow-dom/reference-target/tentative/gethtml-serialization.html`（k233 余 2F：case-1 声明式序位＋case-2 空值 `=""`）
- 刀面：part05.js（+38/−4）＋part06.js（+21）；目标页 **1P/2F → 3P/0F（RC=0）**

## 红相（修复前，bin 含兄弟席 k233f WIP 混合字节，显式记录）

got = `<template …shadowrootreferencetarget="target">\n    <span id="target"></span>\n  <span id="target"></span>\n  </template>`——**span 双拷贝＋空白文本全残留**（removeWhitespaceNodes 的 NodeIterator 删除空转）。

## 根因谱（三缺口，zz 探针 11 轮逐环定谳）

1. **缺口②（span 双拷贝）＝getHTML 序列化域装 s173 镜像与 s176 绑定表叠加**。`_zwResolveRoot180` 注册表分支（part05:10533）先调 `_zwDeclarativeShadowEnsureMirrors`（appendChild 追加 `_handleChildren`），同函数后段 `_handleChildNodes` 再触发 s176 内容绑定——两旗标（mirrored/contentBound）独立，先绑后镜像时表 3→6 kids。探针实锤：q0 先绑定后 kids1=3 → getHTML 后 kids3=6。
2. **缺口①（空白残留）＝s176 k201 文本臂产物缺 `_zwNodeParent` 反链**。R129 文本臂（part04 get trap remove 供给）摘 `_handleChildren` 表的依据即 `_zwNodeParent[handle]`；缺失时 remove 仅走引擎面 `__zw_remove_handle` 而表不摘＝静默空转（探针 removed=2/0 kids2=3）。k201 产物（createTextNode→`_zwIdlOwnMask(_wrapHandle(handle))`）`__zwHandle` truthy（探针 `__n0`/`__n1`），s176 旧盖槽条件 `!__zwHandle` 对其恒 false——`_zwSelPendingParent` 槽从未盖上（探针 t2slot=none）；wrapper trap 父视图本就正确返 SR（探针 t2pn=sr），槽面无害，真正缺席的是反链表。
3. **缺口③（NodeIterator SR 域空视图）＝遍历入口无内容绑定触发**。SR 域 childNodes getter 直读 `_handleChildren` 不触绑（探针 kids0=0→texts=0，removeWhitespaceNodes 全链空转）。**触发域不能宽**：childNodes getter 宽触发已被 k131 实证 P2F（css-mixins ::slotted 判值随 shim 枚举时序漂移，gen3 宽触发 43 页纯语料现 1 P2F）——收窄到显式遍历入口（查询域 _handleQueryFirst/_handleAll 同款先例）。**首版触发点落错路径**：materialize→walkRoot 只服务 TreeWalker 层级方法；`walker.nextNode` 主路径走 **orderInit→collect2**（R51 lazy 步进），完全绕过 walkRoot——探针 iterTexts=0 复现未消后二分拼接体调用图定谳，改双落点（walkRoot＋orderInit 各挂 `_k234EnsureShadowRoot`）。

## 修复面

- part05 `_zwResolveRoot180`：序列化域 EnsureMirrors → **EnsureContent**（k131 查询域撤镜像同构——镜像/sel proxy 二域随首触序漂移，s176 单域是枚举/查询/序列化共同权威；EnsureMirrors 保留给注册面其余调用点）。
- part05 s176 T/C 臂：产物 push 前登记 `_zwNodeParent[handle] = {parentSel:null, parentHandle:rootHandle}`（新 helper `_zwRegisterLeafChildLink176`，part01 顶层表全局可见）。
- part06 `_makeNodeWalker`：新 helper `_k234EnsureShadowRoot`（root 为声明式 shadow 容器时触发 EnsureContent）双落点挂 walkRoot（TreeWalker 层级路径）＋ orderInit（nextNode/previousNode 主路径），幂等 contentBound 旗标。

## 验证

- 拼接体（34 part include 序）`node --check` rc=0；特征串 `_zwRegisterLeafChildLink176`×3（定义 1＋T/C 臂 2）、`_eK234ds`×1 入 release bin（grep -ac）
- 探针链（无查询先行）：kids0=0 → iterTexts=2（③）→ kidsRm=1（①）→ getHTML shadow 段紧凑单 span（②）
- 目标页 solo **3P/0F RC=0**（case-1 序位＋case-2 空值＋case-3 cer 序位全绿）
- 钉面批 12 腿（basics/idlref/imper/ordering/dser/repeats1/repeats2/prorefl/serialization＋labelfor/labeldesc/dommut Unsupported 形）**F=0 零漂**：imper 2700P、prorefl 2676P/0F/1T（页级 Timeout＝load 11.21 墙钟争抢伪影——tests:2677 完成后截断，k233 idl-setters 同形先例；2676 vs 2701 差＝截断进度差非回归）
- 限制记档：css-mixins k131 P2F 钉面页不在本 clone 语料（wpt-data 按 clone 漂移）——修③触发域已收窄到显式遍历入口（区别于 k131 证伪的 childNodes getter 宽触发），css 语料回归交由 css 流下次跑批验证（共享面碰撞协议）

## census

gethtml-serialization 2F 清翻＝**92,589 + 2 → 92,591，距 DC-3 校准线 ≥94,093 = 1,502**。

## 挂账（k235 候选）

1. event-path retargeting 9F+1T（k233 挂账沿用）
2. form 7F（owner 机器域 RT 臂）
3. aria-labelledby 5F（aria-utils 解析域 RT 透传）
4. trap labels 臂挂起机制定谳（k233 挂账沿用）
