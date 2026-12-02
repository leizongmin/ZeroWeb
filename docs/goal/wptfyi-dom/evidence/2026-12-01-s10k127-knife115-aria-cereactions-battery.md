# 刀115 判读：aria* IDL setter CEReactions reaction 补派发（s10k127）

**刀体 commit** `0ba355013`（rebase 重放 `93af52952`，上游 ZRG docs `a5585b740` 并入）：part03/part04/part05 三面＋part202 钉四测。上游钉面语料：`custom-elements/reactions/AriaMixin-string-attributes.html`（20 枚举属性 ×2 子测＝40F）、`AriaMixin-element-attributes.html`（8 Element 反射属性 ×2＝16F）。

## 根因定谳（两面）

1. **枚举 aria setter 早退跳过汇流点**（40F）：part04 set trap `_ZW_ARIA_ENUMS` 臂 `return true` 早退——part05 尾汇流点（`if (moAttr)` → `_ce_dispatchAttrChange`）只覆盖落链尾的分支。plain 串臂（ariaLabel 等）无早退落 sink 恒绿（基线 ariaLabel 2 子测 Pass 佐证通路健康），失败面恰为 20 个枚举属性 × adding/replacing。
2. **ARIA Element 反射假名映射**（16F）：`_zwCeReflectionAttr`（part03）`/^aria[A-Z]/` 通用臂对 `ariaActiveDescendantElement`/`*Elements` 产出 `aria-activedescendantelement` 假名——真实内容属性名 `aria-activedescendant`（`_ZW_ARIA_EL_ATTRS` 表），observedAttributes 不命中 → sink 派发被 observed 过滤吞。

考古纠错一处：初判「null 移除臂已被 `_zwRemoveAttr` 内部派发覆盖」**证伪**——`_zwRemoveAttr`（part01.js:2078）是三行 host-remove helper 无内部派发，part04:5303 的派发属 `removeAttribute` 方法体。因此 null 移除臂早退同样是零派发缺口（reactions 语料 AriaMixin 页只测 adding/replacing，不入 REMOVED 面；sink new 值回读 absent → null 一并修正）。

## 刀面

- part03 `_zwCeReflectionAttr`：前置 `_ZW_ARIA_EL_ATTRS` 表臂（8 IDL 名 → 真实 attr 名），置于 `^aria[A-Z]` 通用臂之前；
- part03 `_ce_dispatchAttrChange`：第 7 参 `force`——Element 反射 set 同值（`''→''`）仍派发（显式引用态变更即 reaction，replacing 子测期望 `{oldValue:'', newValue:''}`）；既有 16 调用点不传 = 语义零变化；
- part04 枚举臂撤早退落 sink（`_ariaEnum115` 旗标 + plain 臂显式 else 防双写）；aria null 移除臂撤早退（原死代码枚举 null 臂随结构消解删除）；EL 分支 null 臂落 sink、single/list 臂置 `_ceSetForceEl`；
- part05 sink：`(_ceSetForceEl || handle || value == null)` 回读新值（IDL Element 值不可 String 化、移除须读出 null 非 ''），force 透传。

## 钉测试（part202_k115_aria_reaction_pins.rs，4 测全过）

①枚举 adding/replacing 三元组＋null 移除恰单派 ②plain ariaLabel 存量零回归 ③Element 反射 adding（newValue ''）＋replace 同值仍派发＋错型 TypeError 零派发 ④非 observed 枚举零派发内容属性照写。`cargo test -p zero-engine --lib -- k115` test-guard compile-first 包裹。

## solo 探针（wc 腿，冻结 bin `1e261a399b3bedd0a59c1c4456a7a226`）

vs 基线 `/tmp/k114-leg-wc.log`：**REMOVED=56 / ADDED=0，56 行全落 AriaMixin 两页**（40+16），零非目标漂移。P 17864→17106 下移 758＝页预算截断落位带（F 集恒等排除，不入 census）。

## 电池判读（单臂九腿，22:16–22:40Z，24 分钟）

发射头自证：HEAD=93af52952，SHIM3/4/5=刀面 md5 断言过，BIN_MD5=`1e261a399b3bedd0a59c1c4456a7a226`（与 solo 冻结 bin 恒等＝缓存重建字节确定）。

| 腿 | base F/T | post F/T | REMOVED | ADDED |
|---|---|---|---|---|
| solo | 7 | 7 | 0 | 0 |
| domparsing | 143 | 143 | 0 | 0 |
| dom | 11 | 11 | 0 | 0 |
| quirks | 35 | 35 | 0 | 0 |
| **wc** | **918** | **862** | **56** | **0** |
| domxpath | 1 | 1 | 0 | 0 |
| trusted-types | 33 | 33 | 0 | 0 |
| sanitizer-api | 5 | 5 | 0 | 0 |
| reftest | — | — | EXIT=0，725/725（Layout 521＋Text 204） |

wc 56 REMOVED 全为 Fail 行（无 Timeout 变体）、全落 `AriaMixin-string-attributes.html`（40）＋`AriaMixin-element-attributes.html`（16），与 solo 探针一致，零非目标漂移。battery wc P 17864→17911（+47 对 −56F 差 9）＝页预算截断落位带（solo 侧同 F 集曾 −758，截断按 run 语境浮动，F multiset 为权威账，不入归因）。

## census

s10k120 权威八腿 82,257P 基：刀110' +15＋刀112' +16＋刀114' +25＋刀113' +24 → 82,337；**本刀 +56 → 82,393P，距 DC-3 校准线 ≥94,093 余 11,700**。

## 残面（wc 898→842F 构成）

A=ElementInternals ~110F（attachInternals 无实现，下一刀首选）／C=reaction 面 ~70F（document.write counter 22＋DOMTokenList 12＋Table 10——id/className/slot 反射 reaction 同族缺槽）／E=`:defined` 33F／G=shadow tree ownerDocument 32F／D/F/H 其余。

## 协作记

兄弟席 k114-armA 电池复核在飞（solo/domparsing/dom/quirks/wc/domxpath 六腿已完，wc 腿 F 集与本刀基线锚恒等 918=918 diff=0＝锚有效交叉验证）；k115 电池按 burst-gap 串行纪律让其完跑后发射。NOTICE：/tmp/k115-battery-NOTICE.md。
