---
date: 2026-12-19
modules: engine
---

# 解析元素包装器原型链消费 k80 路由占位自命中——own 原型面补装而非替换路由

## 问题

`document-without-browsing-context` 的「Mutation observer watching a DOMParser
document」案：`DOMParser` 产物 `body.append(new Comment())` 抛
`TypeError: Illegal invocation`，而 `appendChild`、`observe` 均正常。同页
`createHTMLDocument` 产物的 `append` 正常。

## 根因

shim 内 `Element.prototype.append/prepend/replaceChildren` 是 k80 泛型 IDL
安装器的**路由占位**（`_defOp` 产物，带 `__zwK80Route === true` 标记）。路由体
读 `this[name]` 后 apply——设计上真实现由 proxy get trap 世界 per-instance 供给
（主文档元素命中 trap 拿到真函数转发）。但 `_zwParseEl` 薄快照包装器（DOMParser
薄文档查询产物）是**真实原型链**消费者：链上无 trap、无 own 供给，`this[name]`
解析回路由占位自身 → `__zwK80Route === true` 自命中抛 Illegal invocation。
既有补装通道 `_r117Install` 只补 detached doc/docEl/body 三个实例，不覆盖原型。

**链 walk 探针定谳法**：对包装器 `getPrototypeOf` 逐 hop 查
`getOwnPropertyDescriptor(hop, 'append')` 并判 `__zwK80Route`——一次定位
`Element.proto append=ROUTE`，避免全 shim 静态追路由安装点。

## 解决

在 `_zwParseEl.prototype` 补 ParentNode own 面（append/prepend/replaceChildren），
复用 `appendChild/insertBefore/removeChild` 基座（→ mut 树接线）。**不替换
Element.prototype 路由占位**：占位的 throw 语义即「非平台对象 Illegal
invocation」的 WebIDL 钉面，替换会引入 P2F 风险面。

## 判别要点

- 「proxy trap 世界正常、原型链消费者抛 Illegal invocation」＝路由占位缺
  真实现的信号；只补薄世界 own 面，不动共享原型。
- 同构面：薄世界 mutation 后 MO 投递须独立派发（observe 经 R189 分支注册
  `__r189:TAG:<seq>` 键，mutation 后 inline 扫描 `__zw_mo_observers` +
  `__zw_mo_flush_lite()`，与 part02 textContent 臂同构）——主汇流点无法寻址
  无 sel/handle 形态。
- 附带教训（同轮 Face A）：薄文档 CDATA 序列化分三层站——薄视图
  （`_zwMSerialize`）、adopt 路由（`_zwParseElAdoptMTree` rewire 实走
  `_zwMOuterHtml`，另一个查询键源序列化器）、收养重建（`_wcRebuildAsHandle`
  直通 plain 对象宿主不可见）。修一处只通一腿，逐站探针定位下一站；最终
  handle 世界无 CDATA 节点型，收养重建臂按「CDATASection 继承 Text」转
  `createTextNode` 承载。
