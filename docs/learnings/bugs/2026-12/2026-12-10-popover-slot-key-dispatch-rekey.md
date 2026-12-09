---
date: 2026-12-10
modules: engine
---

# 状态机键改型必须同步对齐全部注册表键域——popover 槽键两族查表 miss

## 问题描述

刀k265 把 popover 状态机簿记键从「位置 canonical」（`elKey(sel, handle)`，随 k233
收养注入的代际旋转分裂）改为「收养身份槽键」（`'@' + identity`，`_zwTopLayer`/
`_zwPvMode` 等状态表）。改动后 menu 重开焦点被拒、types-with-hints beforetoggle
静默等五页级回归，失败形态分化为两族：

1. **投影族**：`_zwTopLayer['@h']` 在册，但按槽键反查活元素的
   `_zwPvAdoptLiveSel → __zwAdoptFreshFor(frozen, gen)` 返空串——k215 showing
   投影空 → UA display:none 不解除 → 焦点拒。
2. **派发族**：隐藏行为、栈序、终态全对，但页面 `addEventListener` 注册的
   beforetoggle 监听不触发（探针 ev=[] vs base ["hint","auto"]）——
   `_zwHidePopover` 把同一槽键直传 `_dispatchWithBubble`，`_dispatchToListeners`
   按 `_listenerStore[targetKey]` 查表 miss（监听注册在 proxy 捕获 sel 域），
   早退返真，隐藏照常走完＝「行为正确、事件静默」。

## 根因分析

状态机键改型时，同一 key 被多个异域注册表消费：状态表（本刀已迁移）、元素解析
通道（k215 投影经 host fresh 反查）、事件监听表（页面注册时点域）、inline handler
编译表。只迁移状态表的键派生，其余表的消费仍按旧域查——miss 不是崩溃而是静默
回默认值（投影返空串、监听表早退返未取消），下游语义各自退化成不同症状页。
派发族尤其隐蔽：A/B 里所有状态断言全过，只有事件序断言红，探针必须记录事件
载荷才能钉死。

两族共享同一判别式修复面：槽键 `'@h'` 与 handle 键 `'@h…'` 同前缀，唯一可靠的
槽键判定是反查表成员资格（`_zwPvAdoptFrozen[key] !== undefined`），前缀判定会
误伤 handle 键域。

## 解决方案

1. 反查 fallback 单点收口：`_zwPvAdoptLiveSel` 在 fresh 反查失绑时回落冻结串
   （稳定化时 wrapper 现场 path，与旧直推同新鲜度）——统一覆盖投影＋四 walk＋
   selfProxy＋清册全部消费站，不在各消费站重复补。
2. 派发入口重键：`_dispatchWithBubble` 入口对槽键（反查表在册判定）重键为
   `_elKey(targetSel, targetHandle)`（捕获 sel 域＝页面注册域），inline handler
   编译与 `_dispatchToListeners` 两个消费站同换；re-parse 后 fresh 域旋转不追，
   与 base 注册域恒同源。

验证形态：插桩探针须含事件载荷记录（ev 数组），不能只断言终态；修复后真页
3/3 采样（types-with-hints 7/7、beforetoggle-opening-event 1/1、
invoker-runtime-id 1/1）＋与 base 二进制逐字对照排除既有红。
