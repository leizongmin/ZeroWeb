# 刀201（s10k201）证据：DSR slotAssignment JS 面接线——slot-assignment 8F→2F、repeats 家族 5F 全灭

日期：2026-12-05 ｜ 基线：k200 收编后 ｜ 电池 bin `e4404a5ef13d08032329b9f39fb332a0`（终形）

## 目标页与锚基线（k200-v2 电池 `/tmp/k200-v2-webcomponents.log`，Fail 多重集）

| 页 | 锚 F | 内容 |
|---|---|---|
| declarative-shadow-dom-slot-assignment.html | 8 | 2 反射（getter/setter）＋6 DSR 面；tests 1-6 用 createElement div（handle 域），tests 7-8 用页面标记 `<div id="div">`（sel 域） |
| declarative-shadow-dom-repeats.html | 2 | re-attach 全参数语义＋keep-first |
| declarative-shadow-dom-repeats-slot-assignment.html | 2 | re-attach 不改 slotAssignment |
| declarative-shadow-dom-repeats-2.html | 1 | keep-first（textContent "1"） |
| declarative-shadow-dom-slot-assignment-serialization.html | 3 | getHTML 序列化次序断言（wrapper＝页面标记 div，sel 域） |

模型层已完整（前置刀）：`crates/dom/src/document/shadow.rs` 物化已枚举捕获 `shadowrootslotassignment`（manual/named、ASCII 小写、invalid→Named），`ShadowRootData.slot_assignment` 在册。缺口全在 JS 面：shim 视图与 IDL 均硬编码 `'named'`。

## 刀面（4 文件 12 面）

| 文件 | 臂 | 内容 |
|---|---|---|
| js_dom_bridge.rs | `shadow_root_entry_json` | 解构加 `sa`，`"sr"` JSON 加 `"sa":"manual/named"` 键 |
| js_dom_bridge.rs | `declarative_shadow_deep_json_doc` | 同形顶层 `"sa"` 键（hydrate 深构造器） |
| part03.js | R5432 块 | template `shadowRootSlotAssignment` 访问器：getter 缺席/非 'manual'（ASCII 小写）→'named'、'MANUAL' 大小写不敏感；setter **write-through**（非法值原样落属性，与 shadowRootMode limited setter 反形——WPT reflection setter 案 `getAttribute === 'invalid'`） |
| part04.js | shadow handle 派发 | `slotAssignment` prop 臂（`_shadowHandleMeta[handle].slotAssignment === 'manual'`）——命令式/声明式根 handle 域 IDL 读 |
| part04.js | setter 派发名单 | `shadowRootSlotAssignment` 入 part04:17580 派发名单（缺派发时赋值落 expando 遮蔽原型 setter，getAttribute 恒 null——reflection setter 案根因） |
| part04.js | textContent 容器臂 | `_isContainerHandle` 臂加 `_zwDeclarativeShadowEnsureContent` 触发（textContent 直读不触发惰性绑定 → repeats『keep only the first』expected "Open" got ''） |
| part05.js | `_zwDeclarativeShadowHydrate` | meta 写 `slotAssignment: (_dsInfo.sa === 'manual') ? 'manual' : 'named'` |
| part05.js | `_zwAttachDeclarativeSRView` | root 字面量加 `slotAssignment` 字段（face 12——初版漏缺致 handle 域 setHTMLUnsafe 探针 sr 正常而 sa undefined） |
| part05.js | `_zwBuildEchoSRViewFromTemplate` | root 字面量 `slotAssignment:'named'`＋模板属性回读（`shadowrootslotassignment` ASCII 小写枚举化） |
| part05.js | `_zwTransferDeclarativeSR` / `_zwConsumeCloneEchoSR` | meta 写随转移/克隆继承 slotAssignment |
| part05.js | `_zwDeclarativeShadowEnsureContent` | 深条目 T/C 臂：`k==='T'`→createTextNode、`k==='C'`→createComment（此前只绑 E 条目——纯文本影子内容 repeats "Open"/"1" 读空根因） |
| part05.js | re-attach 双域 | **比较收窄仅 mode**（whatwg/dom#831＋html PR#10069/12267 订正：delegatesFocus/clonable/serializable/slotAssignment 差异不抛不改，根状态保持）；相等→清空内容＋`declarative` 翻转 false（一次性）＋返既有根；翻转后轻量域 gate 重构为恒抛臂（旧 `declarative !== false` 门使后续 attachShadow 落穿**新建臂**）；清空面补 `contentBound = true` 冻结（防后续 textContent 触发 ensure 复活引擎侧内容） |

## 过程假象与订正（判读教训）

1. **probe5 假翻转**：stash pop 后未重建 bin 即跑探针得 sr=open——旧 bin 残留产物。重建后复跑定谳（memory「solo-probe-series-wip-binary-drift」再命中）。
2. **face 12 漏缺疑似 REG**：handle 域 setHTMLUnsafe 探针 sr=open 而 sa=undefined——真因 `_zwAttachDeclarativeSRView`（deep-JSON 视图构造器）漏加字段，非回归。
3. **轻量域落穿**：declarative 翻转后 gate `declarative !== false` 使第二次 attachShadow 落到新建臂（应恒抛）——重构为 `if (_dsPre180) { if (declarative === false) throw; ... }` 结构。
4. **序列化模板回显非缺陷**：await settle 后 getHTML 仍含 `<template shadowrootmode...>`＝规范行为（声明式影子根序列化回模板形态），勿按「未物化」误读。

## 残 2F 归因：sel 域 setHTMLUnsafe 同 turn 读为既有架构缺口（挂账，非本刀域）

slot-assignment tests 7-8（页面标记 div，sel 域）同步 setHTMLUnsafe 后元素级查询 miss（host=null）。三证定谳非本刀 REG：

1. 旧 bin（k200-v2 锚）同 2F 双红。
2. **非 DSR 形态同样 miss**（探针 `/tmp/k201-probe-backup/zz-k201-t78.html` 变体）：`div.setHTMLUnsafe('<p id="pp">hi</p>')` 后 `div.querySelector('#pp')` → null，而 innerHTML 读有内容——缺口与 slotAssignment/DSR 无关。
3. await 50ms 后查询命中且 `sr=open sa=manual`——mutation 队列异步 apply（task 界 settle），DSR 物化面本身完整；settle 后序列化回显模板＝规范形。

机制：innerHTML/childNodes 读路径经 `_zwLocalChildNodes` 消费 A-DC2 种子（同 turn 可观测），而**元素级 querySelector 的查询源 `_zwMOuterHtml` 快照走引擎域**（flush 前 stale）——种子消费未接查询源。document 级查询有种子/by-id 索引回退故命中。修复位＝查询源接种子消费（`_zwMQueryAll` 序列化源），波及 R188 镜像判定/matches funnel 等共享面，独立刀位。

同根余面：**slot-assignment-serialization 3F**（wrapper＝页面标记 div，sel 域同步查询 miss → host=null，三案断言均未达序列化步）——挂账合计 5F 潜面。

## REG sweep（20 页 solo，锚 Fail 多重集比对）

零 NEW；14 键已证增益（GONE 键在 solo 日志以 Pass 行在场）；12 页多重集恒等：

| 页 | Δ | 已证 |
|---|---|---|
| slot-assignment | −6 | 6 键全 Pass（8/8 子测齐跑无截断） |
| repeats | −2 | 两键 Pass |
| repeats-slot-assignment | −2 | 两键 Pass |
| repeats-2 | −1 | 键 Pass |
| attachShadow-with-ShadowRoot | −1 | 键 Pass |
| ShadowRoot-interface | −2 | 两键 Pass |
| opt-in | −4 | **截断语境不可证**（solo 72 行＜电池 ~117 行，4 键整缺席）——电池仲裁结果＝未修复仍 4F（见下节） |
| 其余 12 页 | 0 | 多重集恒等（含 serialization 3F、disabled-shadow 1F 恒） |

## 电池判读（wc 腿，bin `e4404a5e`，2026-12-05 19:56–20:04，8 分钟无争抢）

**F 496→478（−18）＝NEW 0 零 REG**，T 10→10 恒等，P 17,760→18,163（+403＝gethtml.html 截断噪声 +395〔在案族〕＋增益 − zz 出清，算术闭合）。

| GONE 构成 | 键数 | 性质 |
|---|---|---|
| slot-assignment | 6 | 刀靶（6 键 solo 已证 Pass） |
| repeats / repeats-slot-assignment / repeats-2 | 5 | 刀靶 |
| ShadowRoot-interface | 2 | 增益（T/C 内容绑定外溢；solo 已证 Pass） |
| attachShadow-with-ShadowRoot | 1 | 增益（solo 已证 Pass） |
| imperative-slot-api | 1 | 增益——`attachShadow can take slotAssignment parameter.` F→P 精确翻转（命令式 init slotAssignment 落 meta、handle 派发臂读出，k201 域内） |
| zz-k200c1/c4/c5-probe | 3 | 探针页出清（树已删，备份 /tmp/k201-probe-backup/；锚含其 7P 同域出清） |

opt-in 4 键电池仍在 F（solo 截断语境疑问关闭＝未修复非增益）；serialization 3F 恒（sel 域挂账）；slot-assignment 残 2F 恒（sel 域挂账）；imperative-slot-api 残 1F（`Assigning invalid nodes should be allowed`＝slottable 校验域，既有）。

**census 折叠取确定性 +15**（真实 F→P 键；zz 3 键＝页出清噪声不折）＝92,303＋15→**92,318，距 DC-3 校准线 ≥94,093 剩 1,775**。

## 挂账

- sel 域 setHTMLUnsafe 同 turn 元素查询缺口（5F 潜面：slot-assignment tests 7-8 ＋ serialization 3F）——查询源种子消费独立刀。
- DSR disabledFeatures 模型级时序缺口（1F，disabled-shadow 页恒）——维持旧账。
- shadowrootadoptedstylesheets 19F 簇（import map/CSSOM 4 层刀面）——维持旧账。
