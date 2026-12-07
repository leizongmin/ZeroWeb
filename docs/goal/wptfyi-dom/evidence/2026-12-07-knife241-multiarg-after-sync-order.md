# 刀k241：多项 `.before()`/`.after()` 漏斗同步窗批内序收口——按位型锚泛化＋overlay 延后判据去 `!inSeen` 门＋handle/fragment 反链随真父＋跨父移出旧父 removed 记账

- 日期：2026-12-07
- 刀面：`crates/engine/src/js_dom_shim/part05.js` 单文件（①overlay `_zwOverlayPendingChildNodes` 批内延后判据去 `!inSeen` 门；②漏斗 `_insertAdjacentVariadic` afterend 位型锚反向链改写 `_r4600nxtFor`（k240 sel 臂内联形泛化）；③位型槽父 `_k240SlotParent` 提取到项循环外，handle/fragment 反链 parentSel 随真插入父；④fragment 展开子 afterend 子级链；⑤sel 支跨父移出补旧父 `_mo_notify` removed 记账（R182 对齐））
- 判读 bin：`e44eaeb83aedb63e500734da3f337b0d`
- 基线 bin：`83ccb46cccf5b7525979687fd43fd7c6`（k240 收编保留 bin `/tmp/k240-bin`，md5 复验过）
- 靶：k240 挂账首项——多项 `.after()` 漏斗同步窗批内序倒挂（旧 `_r4600nxtFor` 反序位型正向链）＋probe 揭示的同漏斗多面

## 红相分解（probe zz-k241-probe1 八面矩阵，判读后已删；备份 `/tmp/k241-probe1-backup.html`）

基线 bin（arm A `83ccb46c`）八面：T1 sel 项 after 双参重排 PASS（首版探针参数序=标记序 no-op 假绿，重设计为 after(B,A) 后基线**仍 PASS**——afterend sel 臂 k240 反向链已对）；**T2 sel 项 before 双参 FAIL**（期望 `[x,A,B,y]` 实得 `[x,B,y,A]`）；**T3/T4 handle 项 after/before FAIL**（实得 `[x,y]`——新项同步窗**不可见**）；**T5 fragment after FAIL**（同不可见）；T6 多批 after(a)+after(b) PASS（单批 viable-next 锚 k240 已对）；**T7 混合 sel+handle+text FAIL**（handle/text 项缺位）；**T8 label 跨父移出 FAIL**（L8 子视图 `##text,in8a,in8b` 残影——labels 消费链 stale）。

根因四层（probe2 恒红 dump 壳＋debug bin trace 定谳，`FW:/MB:/CL:/MR:` 四点 trace）：

1. **T2＝overlay 延后判据 `!inSeen` 门对同父移动失明**：`CL:c2a next=c2b inAddSet=true inSeen=true ord=A`——同父移动的 sel 子是基底成员，锚（B）在 `_resSeen` 恒真，dc2-s10k9 两轮拓扑永不生效，批内链 A→B→ctx 按桶序裸跑：A 按锚 B 的**旧位**重定位（R5240 调整后恰回原位 no-op）、B 随后跳新位把 A 甩在旧位。去门后 A 延入第二轮按锚已并新位精插（手推 [a,b] 处理序逐位复算 [x,A,B,y] 成立）。
2. **T3/T4/T5/T7＝handle/fragment 反链 parentSel 恒落上下文 sel**：k240 只把 sel 支槽与桶键改随真父，`_zwNodeParent[handle].parentSel` 仍＝上下文——真父视图合并 `link.parentSel !== sel` 早退，createElement/fragment/文本项同步窗对真父不可见。
3. **afterend 位型锚正向链只对未反序位型成立**：`_r4600nxtFor` 对 afterend 初值仍正向链（items 已反序＝批内倒挂），handle/fragment 支无 k240 的 sel 臂内反向链特例。
4. **T8＝漏斗跨父移出缺旧父 removed 记账**：R182（insertAdjacentElement sel 臂）有 `_mo_notify(oldParent,…,removed:[el])` 半，漏斗 sel 支旧缺——真身移出后旧父视图基座残影滞留（labels 消费链 stale）。

## 刀面（part05 +55/−17）

1. **overlay 延后判据**：`bucket.addedSet.has(anchor)` 即延入第二轮（去 `!_resSeen.has(anchor)` 门）——锚已并（同父移动/增量后缀）延入第二轮等价精插零行为差；锚是同批条目但终不并（link 不匹配）拓扑回落登记序＝旧形。
2. **afterend 位型锚反向链**：真父可解析时改写 `_r4600nxtFor`＝`[viableNext, items[0], items[1], …]`（批首项＝末插项树序后继＝viable-next，其余项后继＝前一插入项）；不可解析回落旧正向链＝零 REG。sel/handle/fragment/文本四支共用一链，k240 臂内 afterend 特例撤。
3. **handle/fragment 反链随真父**：`parentSel: _k240SlotParent`（提取到项循环外的位型常量）；fragment 展开子加 afterend 子级链（前子后继＝后一子，末子后继＝项级锚）。
4. **跨父移出旧父 removed 记账**：sel 支槽写前读旧父（`item.parentNode`，slot 未覆写时读旧——R182 同序），异父 `_mo_notify(oldSel, null, {removed:[item]})`；同父移动（t5/t6）不派＝零变化。handle 项跨父旧父视图自愈（桶条目 link.parentSel 翻转后 `!== sel` 跳并）无需记账。

## 验证

### probe1 八面全绿（刀 bin `e44eaeb8`，solo guard）

T1-T8 全 PASS（含 children live 集合序、labels 消费链、混合参数批内序）。探针三轮假阳订正：参数序=标记序 no-op 假绿（T1 重设计 after(B,A)）、`##text` 序列化格式误写（期望串）、非 labelable `<em>` 无 `.labels`（换 `<input>`）。

### solo 配对（串行，arm A `83ccb46c`／arm B `e44eaeb8`）

| 页 | arm A | arm B | 判读 |
|---|---|---|---|
| dom/nodes/ChildNode-after | 45P/0F | 45P/0F | 守绿 |
| dom/nodes/ChildNode-before | 45P/0F | 45P/0F | 守绿 |
| dom/nodes/ParentNode-append | 25P/0F | 25P/0F | 守绿 |
| dom/nodes/ParentNode-prepend | 22P/0F | 22P/0F | 守绿 |
| shadow-dom/reference-target/tentative/label-descendant | 22P/0F | 22P/0F | k240 增益保持 |
| shadow-dom/reference-target/tentative/label-for | 12P/0F | 12P/0F | 守绿 |
| shadow-dom/reference-target/tentative/dom-mutation | 15P/0F | 15P/0F | 守绿 |

### 电池 A/B（`/tmp/k241-ab.sh`，串行四腿：dom＋wc 双语料 × 双臂，md5 断言过，探针页发射前已删）

**dom 语料**（388 页/臂，页面级 python 直读原始日志逐页 P/F/T 表）：

- 差异恰 3 页：

| 页 | arm A `83ccb46c` | arm B `e44eaeb8` | 判读 |
|---|---|---|---|
| dom/nodes/remove-next-sibling-during-replace-with.html | P0/F1 | **P1/F0** | F→P 1:1 翻转＝刀靶实锤 |
| dom/ranges/Range-mutations-dataChange.html | P700/T1 | P639/T1 | 截断深度样本（A 深 B 浅 61P），F/T 恒等＝已知抖动族 |
| dom/ranges/Range-mutations-replaceData.html | P746/T1 | P654/T1 | 同上（92P），非刀信号 |

- 双臂 Fail/Timeout 名集差恰 `remove-next-sibling-during-replace-with` 一行 → REG=0；其余既有红面（event-disabled-dynamic T、Event-dispatch-on-disabled F、keypress-dispatch-crash F、cross-origin-named-access T、idlharness @@unscopables F）双臂恒等。
- 翻转机制：`target.replaceWith(template.content.cloneNode(true))`——fragment 展开支真父 `parentSel`＋afterend 子级链；fragment 内嵌 `<script>` 展开中途同步 `querySelector('b').remove()`，末断言 `container.innerHTML` 严格相等——旧形 fragment 子项桶/锚落上下文＝序错红，刀后真父视图合并对齐。
- 判读纪律教训：norm+comm 行级对账（GONE 154/NEWIN 1）被跨页同名子测搅乱（Range-mutations 家族多页共享子测名，comm 对重复行对齐失真）；页面级带页名 python 直读才是权威，先前 pagesum 曾 A/B 方向记反已废弃重做。

**wc 语料**（363 页/臂，同法）：

- 差异恰 2 页，**Fail 集 205 行双臂恒等 → REG=0**：

| 页 | arm A `83ccb46c` | arm B `e44eaeb8` | 判读 |
|---|---|---|---|
| shadow-dom/declarative/gethtml.html | P2712/T1 | P3618/T1 | 页预算截断深度浮动族（k233/238/239/240 同域沿承；k240 双臂同 bin Δ+841 方差在案）＝非刀信号 |
| shadow-dom/reference-target/tentative/property-reflection.html | P2677/F0/T1 | P2701/F0/T0 | 整页 Timeout wobble 抽签（+24P 全 Pass、零新 F/T＝超时抖动恢复形，interface-objects 整页 wobble 同族）＝非刀信号非 REG |

- GONE 唯一行＝property-reflection 的 T: 行；NEWIN 930＝gethtml 906P＋property-reflection 24P。
- 挂账纪律沿用：gethtml 截断族持续污染电池绝对计数（行级 NEWIN 930 之 97% 为该族，页面级闭环后归零）。

## census

+1（dom/nodes/remove-next-sibling-during-replace-with.html P0F1→P1F0）→ **92,668，距 DC-3 ≥94,093 = 1,425**。wc 语料零增益（gethtml/property-reflection 浮动均非刀信号）。

## 挂账

- querySelector/document 域 host 视图同步窗 stale（k240 probe2 T2 `qs=o1`，apply 后自愈）——独立消费面，本刀未触。
- gethtml.html 页预算截断深度浮动族持续污染电池绝对计数（k233/k238/k239/k240 同域沿承）。
- handle 项经漏斗跨父移出时旧 handle 父视图依赖 `_handleChildren` 剔除（`_zwDetachFromRegistry`）与 sel 父桶条目 link 翻转自愈——无 removed 记账面（现有消费面未见红，未扩）。
