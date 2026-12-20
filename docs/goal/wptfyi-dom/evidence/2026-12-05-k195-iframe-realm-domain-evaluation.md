# 刀195 · iframe realm 域评估定谳＋Geometry 族子窗转发面（djcr T1 F→P）

日期：2026-12-05。基线：HEAD `89cabe29f`（k194b 收账后）；判读 bin `8d296e6a3cde9327a88b5d8911d913af`；SRC-FREEZE `part05.js 52ca4f22f965030f72aa4b58a5432371`。基线腿：`/tmp/k194b-leg-{webidl,dom,units}.log`（k194b 电池 bin `b2de5c82`，即当前已推态）。本轮腿：`/tmp/k195-leg-*.log`、发射转录 `/tmp/k195-battery-main.log`。探针页 zz-k195-djcr/zz-k195-surface 判读后已删、未入库。

## 1 · 域评估定谳（k195 题旨）

k183 挂账「default-toJSON-cross-realm 2F 待 iframe realm 域基建轮」的域评估收口：

- **域池**：webidl djcr 2F＋wnp 6F（k193 定谳跨子测 realm 污染域）＝8F；潜在池＝skip 规则遮蔽的 current-realm.html（168 行）＋has-instance.html（26 行，跨 realm 身份断言面）；dom 腿 @@unscopables 1F（worker realm 分型，runner 侧独立机制）。
- **三层根因**（探针 k195-djcr/k195-surface dump＋shim 考古）：
  - **Layer A＝子窗接口面缺口**：iframe 子窗门面（`_zwMakeIframeWin`，part05）的接口转发面只覆盖 HTML 元素接口族（R181 `__zwHtmlTagIface` 值集＋k117h `_zwHtmlElementIfaces` 全清单补转）——Geometry 族（DOMRectReadOnly 等，Geometry Interfaces spec §3-5）非元素接口不在任何清单 → `other.DOMRectReadOnly` undefined → djcr T1 TypeError。主窗有（part01:11478＋`_zwDomRectProto` 含 toJSON）。
  - **Layer B＝单 realm 近似既定边界**：子窗无独立 realm——R187 `Object` 转发为绑定构造器（`BoundObject.prototype = globalThis.Object.prototype`，原型与主 realm 共一对象，探针 ctorDiff=true/protoDiff=false 双标签代码级闭环）；s376 JS 内建同引用转发，注记明言「跨 realm intrinsic distinctness 与 per-realm 默认 this 案不支持，维持单 realm 近似既定边界」。djcr 断言 `getPrototypeOf(json) === other.Object.prototype` 在共享原型模型下两侧同值。
  - **Layer C＝DOMQuad 引擎级缺席**：`typeof DOMQuad === 'undefined'` 主窗亦然——geometry 族 DOMQuad 未实现，djcr T2 独立缺口（不属 realm 域）。
- **Path 判定**：Path A 真 realm（每 iframe 独立 v8::Context，worker.rs:779 先例）——iframe 同步跨窗 DOM 共享（parent.document、named access、事件跨文档冒泡）远超 worker 的结构化克隆边界，属架构刀不合 DC-3 冲刺；Path B 门面深化——原型克隆（B）爆炸半径大（cross-realm instanceof/identity 断言面大量现存通过），realm 感知对象创建（C）在共享原型模型下无判别意义。**评估结论＝realm 域不作为整体手术刀位；仅 Layer A 缺口可廉价拿下。**

## 2 · 刀面（part05 +17）

k117h 块尾新增 Geometry 构造器转发（`_k195GeoIfaces` 七名清单：DOMRectReadOnly/DOMRect/DOMPointReadOnly/DOMPoint/DOMMatrixReadOnly/DOMMatrix/DOMQuad；幂等守卫 `win[x]===undefined && typeof globalThis[x]==='function'`——引擎未实现名天然跳过，DOMQuad 落库后自动纳入转发）。R181/k117h 同模式主窗构造器直引；单 realm 近似边界不变（注释载明）。

## 3 · solo 验证

拼接 shim node --check 34 chunks 过（/tmp/k195-shim-concat.js）。bin 字节断言 `grep -a -c _k195GeoIfaces`＝3 命中（ugrep 二进制模式静默零匹配假阴性一例——须 `-a`，与 wptlog 二进制假绿判例同族）。solo djcr：`Pass … creates result object in its realm`（T1 F→P）＋T2 仍 Fail（DOMQuad undefined，预期）；rc=1＝余 T2。

## 4 · 电池判读

launch 23:51:47Z（pid 1106037，flock 单例；bin 四照会 BEFORE=MID1=MID2=AFTER=`8d296e6a`，SRC-FREEZE `part05.js 52ca4f22` 在册 /tmp/k195-battery-main.log）：

- **webidl 腿**：P=445 F=11 T=。multiset 对 k194b 基线（444/10）：F ADDED 两枚＝**本轮自建探针页**（zz-k195-djcr/zz-k195-surface dump 设计形，基线电池发射早于探针创建故不在案）；剥探针页后 F=9 对基线 10，comm＝REMOVED=1（恰 djcr T1）/ADDED=0，P ADDED=1（恰 djcr T1）/REMOVED=0，ΔP+1=−ΔF 闭合。**零迁移，唯一真实变化＝目标面 F→P**。
- **dom 腿**：P=59762 F=3 T=4 对基线 60132/3/5。F multiset comm 双向空（3=3 恒等）；T 唯一差＝interface-objects.html 本轮未打 Timeout 标记（既有 ~13% wobble 有利向，行级 Pass 两轮全在案＝「子测行全在案零丢失」签名，非刀致）；P 逐页位移**仅 2 页**＝Range-mutations-{replaceData −188,dataChange −182}（判例内截断噪声带），余 ~384 页零漂移。零迁移。
- **units 腿**：330 passed; 0 failed; 76 ignored＝k194b 锚恒等。

## 5 · 残池更新与挂账

- webidl 残池 10F→**9F**：djcr 2F→1F（余 T2＝DOMQuad 引擎级缺席，归 geometry 族缺口独立刀位）；wnp 6F（真 realm 域）＋DefineOwnProperty 2F（k178 V8 Proxy 天花板）不变。
- **真 realm 域挂账**（不手术）：wnp 6F＋潜在池 current-realm.html/has-instance.html（skip 规则遮蔽）＋dom @@unscopables 1F（runner worker 分型）——待 iframe 真 realm 架构轮（Path A：worker.rs:779 独立 v8::Context 先例，iframe 同步跨窗 DOM 共享为成本主体）。
- **census**：本刀 +1（实测轨 fold 挂账顺延：k173 基 91,424 起 k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋本刀 +1 并轨下轮实测收账；放大轨账面 94,138 同延）。

