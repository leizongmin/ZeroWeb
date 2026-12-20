---
date: 2026-12-14
modules: engine
---

# 无身份流物化节点的同步真源＝容器 childNodes 视图成员基线门

## 问题描述

streamBefore/prepend 流式插入的锚位移检测（页面在流中途 `ref.remove()`）
在 ZeroWeb shim 里检不出：`_p15AnchorDead` 位检 `refS.parentNode !== containerS`
恒判活（close 误 fulfilled、defer 照跑、after-removal 照落）。

## 根因分析

三个看似可用的真源逐一被探针证伪：

1. **parentNode 位检**：流物化近邻落位给锚 facade 盖 `_zwSelPendingParent`
   槽（parentHandle 形），清槽门只清 parentSel 形 → remove() 后 parentNode
   恒读旧挂点（probe 实证 refpn=ph 稳态、树已删）。
2. **`contains(refS)`**：`_zwNodeContains` 沿 `other.parentNode` 上行——
   继承同一 stale 槽链，直抵容器恒真。
3. **removed 标记表直查**：`__zwPa2RemovedTables` 里标记键命中
   （selHit=1），但锚 facade 无 `__zwSelector`/`__zwHandle`——方法体内
   `this` 是 mask proxy 解包后的引擎形 wrapper，身份章只在页面形 get trap
   供应；remove() 的章落在页面新铸 facade 的 sel 键上，锚对象查不到。

底层不对称：**跨形态 facade 的身份供应不对称**（页面形 proxy 有 trap 供
章，引擎形 wrapper/流物化 mock 全缺），任何按身份键的查表对后者天然失效。

## 解决方案

容器 `childNodes` 同步视图成员身份扫描：活节点 `inV=1`，remove() 后**同刻**
`inV=0`（视图 splice 同步，probe nk 4→5 稳定），比较用 JS 对象 identity，
不依赖任何章形态。配**创建时基线门**：锚快照同步域扫一次成员，基线在视图
→成员离席＝位移真信号；基线不在视图（wired facade 重包裹、模板 contents
路由等视图语义未证形态）→回落原位检，行为零变化——严格 additive，零误伤
活锚（写拒族 12 案全绿实证）。

避免方式：对流物化/解析产物判活，先确认候选真源在**引擎形 wrapper** 上
是否可达（`Object.keys` 直测自有章），不可达即换视图成员扫描＋基线门；
勿在 kick/异步回调域补章——章必须先于落位 wire（handle 随 insertBefore
入树），事后补章与宿主树节点断链。
