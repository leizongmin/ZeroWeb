---
date: 2026-12-05
modules: engine/js_dom_shim
---

# shim DOM 读路径种子消费不对称：innerHTML/childNodes 接种子而元素级查询源不接

## 问题

刀 k201 收编 declarative-shadow-dom-slot-assignment.html 的 2 个残 F
（tests 7-8：页面标记 `<div id="div">` 上 `setHTMLUnsafe` 后同步
`div.querySelector('#host')` 返 null）。初看像 DSR 物化缺口，深入排查后
发现与 DSR 无关：非 DSR 内容（`<p id="pp">`）同样 miss，而
`document.querySelector('#pp')` 能命中、`div.innerHTML` 读有内容。

## 根因分析

sel 域 `setHTMLUnsafe` 的写走 mutation 队列**异步 apply**（task 界
settle；await 50ms 后一切正确）。为保同 turn 可观测，shim 侧解析产物
注册「元素种子」（`_zwRegisterFragEl`），读路径按 A-DC2 设计经
`_zwLocalChildNodes` 消费种子——**但只有部分读路径接了**：

- 已接：`innerHTML`/`childNodes`/`firstElementChild` getter（part04
  多处显式消费 `_zwLocalChildNodes`）。
- 未接：元素级 `querySelector` 的查询源。`_zwMQueryAll`（part03）
  把查询源序列化交给 `_zwMOuterHtml(n)`——走引擎快照域，flush 前是
  stale（写入前）内容 → 目标元素不在查询源 → miss。
- document 级查询另有种子/by-id 索引回退，故 `document.querySelector`
  命中而元素级 miss——两侧不对称正是定位线索。

排查时先入为主按「DSR 物化缺口」归因，A/B 旧 bin 双红也只是证明「既有」，
直到用非 DSR 最小探针才排除 DSR 域。

## 解决方案

本刀挂账未修（5F 潜面：slot-assignment tests 7-8 ＋
slot-assignment-serialization 3F 同根）。修复位＝`_zwMQueryAll` 的
序列化源在节点带活性种子时改从种子面构建（或 `_zwMOuterHtml` 对种子
节点消费 `_zwLocalChildNodes`），但该函数是共享面（R188 镜像判定、
matches funnel、R173/R310b 序列化比对键都吃它的产物），改读源有宽
爆炸半径，需独立刀位评估。

## 判读要点

- 「同 turn 写后读」类失败先按读路径逐个盘点种子消费覆盖面，再归因
  写面；写已入队、部分读路径能看到内容、另一些看不到＝消费不对称，
  不是写失败。
- 元素级查询 miss 而 document 级命中的不对称是消费面差异的显影器。
- 引擎侧物化正确（await 后全绿）说明 mutation 队列本身健康；异步 apply
  是架构常态，同 turn 观测缺口属 shim 读面。
- 最小非目标域探针（去掉怀疑的特性只留交互骨架）是排除「疑似特性
  缺口」的最快路径——本例早跑非 DSR 探针可省一轮 A/B。
