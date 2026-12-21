---
date: 2026-12-19
modules: engine
---

# popover 稳定键路径表碰撞不可 shim 局部修复——巧合稳态下触发点修复必须全页验证

## 问题描述

刀k450 勘根 popover-focus.html 19F 波（wptfyi-html）：div1 的 modal 步
`Opening a modal dialog should hide the popover` 红 → dialog 泄漏劫持后续 17F。
插桩定谳根因：div0 被 `appendChild` no-op move 后，div1 顶替其旧位置键
`body > div:nth-child(1)`，`_zwPvStableKey` 按**位置 sel 字符串**查 `__zwAdoptKeys`
（路径→identity 表）命中 div0 的 identity → div1 继承槽 `@__n9`；真页 10 个 popover
依次 remove+append 顶位形成链式共享槽。栈列表对 `@__n9` 解析出 handle 域收养坏代理
（`__zwSelector=''`、`isConnected=0`），walk-hide 抛 NotConnected 被吞 → top-layer 滞留
→ `:popover-open` 恒 true。

## 根因分析

1. **宿主侧表失效缺失**：节点移动后 `__zwAdoptKeys` 旧路径项不失效/迁移，路径字符串
   查表在「新居住者 ≠ 注册者」时必然碰撞。修复点在 js_dom_bridge.rs adopt 机制，
   不在 shim。
2. **巧合稳态**：基线的共享槽＋坏代理吞错形成了自洽的动力学平衡（div2+ 的 modal 步
   「碰巧」通过、劫持波可预期）。对解析层任何局部改动都打破平衡：
   - 锚定代理回退（k342 值形对象）：wrapper 冻结章 sel 对已位移元素是旧路径，
     walk-hide 沿旧路径派发打错元素 → 真页 23F（基线 19F）。
   - 坏命中放行 adopt-live：disconnect-hide 站的坏代理 isConnected 假阴恰是 remove 步
     所需收口兜底，换 connected 代理反致条目滞留 → 22F。
   - hide-until 尾部残留收口相：改 ESC/invoker 相位连锁 → 24F。
3. **round-trip 根修否决**：查表命中后验证 identity live sel 与查询 sel 一致——
   wrapper 章 `__zwSelector` 恒创建形（不随 drain 刷新）而 host live sel 随 drain 刷新，
   两章分叉窗内 div0 的稳定键输入恒旧路径 → turn 内（host live 同旧）接受落 `@__n9`、
   drain 后拒绝回落旧路径键 → 跨 drain 键分裂，k264 split-brain（probe-e）回归。

## 解决方案

- 本面 parked：shim 四变体（k450）＋宿主侧去重臂占用者校验 v5（k451）全负结果
  存档（`evidence/2026-12-19-k450-popover-focus-stable-key-collision.md` 与
  `evidence/2026-12-19-k451-adopt-dedup-occupant-check-negative.md`，本地不入库，
  结论已同步控制面）。v5 定谳＝查询时点占用者比对在 pre-drain 视图 stale 窗
  双向不可靠（触发点 false-keep 与 corner cases false-reject 同窗并存），碰撞
  继承不经 dedup 臂；确定性修复＝handle 键域迁移，k233 勘面已显式否决
  （爆炸半径不可控）——面转永久挂账，不再作刀面候选。
- **k499 复验（2026-12-21，第六变体再证 parked 判例）**：k498 勘形轮以
  「adopt 命中回解校验」（`__zw_adopt_live_sel_for_handle` 现算 live canonical
  对比 canon 键，mismatch 不收养回落 canon——round-trip 的 canon 域变体，
  k320 NodeId 锚定）再入本面，Phase A 双臂 solo 实证否决：基线 19F 确定性
  （三轮 F 清单逐字节恒等），修复臂同二进制四轮 20F/21F/24F 非确定散布、
  F2P=0，新增失败全部落「Popover corner cases」autofocus 段（k264 accept/
  reject 跨 drain 翻转的散布签名）；撤销重建后基线 19F 恢复恒等。同轮静态
  推演补宿主侧墙：`adopt_after_apply` 对位移节点 purge 旧路径注册（parked
  候选①）不可单独成立——注册面 dedup（`ADOPT_HANDLE_BY_SEL` 命中即复用）
  ＋wrapper 章恒创建形，使 purge 后位移元素的 stale-P 查转命中新占位者的
  新注册 P→H_B，劫持对偶从「B 继承 A」翻转为「A 劫持 B」；字符串表身份
  配 stale wrapper 输入在 purge/keep 两向均歧义，唯一可靠身份仍是
  handle/NodeId 键域（k233 否决域）。
- **方法论**：①失败波勘根先用插桩拿机制铁证再动手（`__zwK450Trace` 门控插桩，
  页尾 collector 断言输出——runner 不回传 console/title，失败断言 message 是唯一
  可靠通道）；②双 div 复刻探针绿 ≠ 真页绿——真页共享槽动力学必须在全页验证，
  每个修复变体重建 runner 后先跑目标页全量 tests 再下结论；③撤销 shim 改动后必须
  重建 runner 再跑基线验证（二进制里嵌的还是旧 shim，见
  [[2026-12-01-wpt-runner-stale-binary-probe-mismatch]] 同源教训）；④五变体全负
  结果本身是产出——阻止后续轮次重走死路；⑤位置键身份模型上，查询时点的
  「占用者校验」类信号不可用：注册时点视图滞后使 keep/reject 双向皆错，
  唯一可靠站位是 journal apply 尾（节点移动事实落定处）；⑥重开 parked 面
  前先检索本档与对应 evidence 负结果清单——k499 与 k450 否决变体仅对比域
  （查询 sel vs canon 键）之差，未跑即应判同构（⑥为 k499 轮补立）。

## 要点

- `__zwAdoptKeys` 路径键在节点移动后指向错位；`_proxyCache['@h']` 槽可命中 handle 域
  收养代理（缺 sel、断连）并短路 adopt-live——三处栈解析站（`_zwPvStackList`、
  `_zwPvLdEndpoint` walk、`_zwPvDisconnectHide`）语义各不相同，站点级「统一修」必然
  破坏某一站的兜底语义。
