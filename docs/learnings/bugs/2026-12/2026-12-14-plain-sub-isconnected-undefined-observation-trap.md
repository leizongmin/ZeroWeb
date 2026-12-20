---
date: 2026-12-14
modules: engine, js-dom-shim
---

# plain 子属性读 undefined 的观测陷阱与 getter 埋点定谳法

## 问题描述

k371 排查流物化 script 判活恒 false 时形成「facade 换绑」假说（同一引擎节点
JS facade 被替换为另一实例），k372b 用 10+ 轮探针仲裁最终证伪。真根因：流物化
script 是 R368 盖章 plain 子（宿主身份只贴 `__zwHandle`，无 get trap），
`isConnected` 属性读返回 **undefined** 而非 false。

## 根因分析

两层观测陷阱叠加使假说长期成立：

1. **`!!undefined === false` 蒙蔽观测**。探针用 `!!el.isConnected` 或
   `el.isConnected === false` 记录，undefined 与 false 折叠为同一 falsy 值。
   「getter 假阴」与「无 getter（属性缺席）」是不同缺陷：前者修 getter 分支，
   后者须补属性服务或绕开属性读。
2. **假说方向锚定后探针只测「值」不测「路径」**。多轮探针都在读
   isConnected 的返回值和宿主映射，直到对 part04 isConnected getter 全分支
   插路径埋点（getter 入口＋每出口 push 到 `globalThis.__zwPathDump`），才
   发现目标对象的读**零留痕**——根本不经该 trap，此前所有分支级推理
   （R5247 门、sel 分支兜底落点）全部落空。

佐证链（handle 形推理为何都断）：`__zwHandle` own prop 由 R368 盖章直贴，
与 get trap 无关——「handle 在」不蕴含「trap 服务在」。

## 解决方案

- 判活消费门（part15 `_p15Connected`）对 `typeof node.isConnected !==
  'boolean'`（undefined 形）以 `__zwHandle` 反查宿主持久 selector 映射＋
  `querySelectorAll` 集合扫描同 handle＋`__zw_contains` 双证判连接。
- 探针仲裁新增纪律：怀疑「属性服务缺失」时，先对供给点 getter 插路径埋点
  验证**可达性**，再推理分支逻辑；埋点零留痕＝读不经此路径，一切分支级
  修复无效。
- 同窗 `querySelector` 返 null 而 `querySelectorAll` 命中（arb10 实测
  `qHandle:"null"`/`qsaSet:"__n6"`）＝单匹配路径 settle 窗 miss 独立缺陷，
  核验逻辑须走集合扫描。

## 避免方式

- 探针记录布尔读一律带类型：`typeof v === 'boolean' ? v : 'nonbool:'+v`。
- 「同一对象 vs 换绑」仲裁先比 `__zwHandle` own prop＋宿主映射全列表，
  再考虑实例更换；「值异常」先证「路径可达」再修「分支逻辑」。
