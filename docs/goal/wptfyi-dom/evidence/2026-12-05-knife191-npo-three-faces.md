# 刀191 · WindowProperties NPO 三面收口（FACE-C 守卫／FACE-B' 子窗名查找／FACE-E ownKeys）

日期：2026-12-05 · 席位：wptfyi-dom 主流 · 前刀：k190（runner 破表守卫，真面 13 行 6P/7F 解锁）

## 刀的动机

k190 条目把 window-named-properties-object.html 整页 crash 解除后，真面 7F 定性为
WindowProperties named properties object 实现面残池。本刀解剖三面并收口可收口者：

- **FACE-C**（读侧 crash 链）：harness AssertionError → get_stack → get_script_url
  → `document.getElementsByTagName("script")`／`document.scripts` 交付集合 slot 1
  恒 undefined 空洞 → `_zwFilterByTagNameNS` 主循环裸读 `el.nodeType` 撞洞
  TypeError 逃出 gETB 全调用 → 任一失败断言的报错消息被 crash 消息替换
  （7F 行消息全为 `Cannot read properties of undefined (reading 'src')`）。
- **FACE-B'**：子 doc 元素（`_zwParseEl` 平包装）缺 R3069 反射臂，IDL `el.name`
  赋值不落内容属性；`_zwChildLookup37` 名扫描只读 `getAttribute('name')` →
  子窗 supported named property 全 miss（探针 zz-k191-name 实证主 doc form
  attr='a'、子 doc form attr=null）。
- **FACE-E**：NPO `[[OwnPropertyKeys]]` 返 `[]`，WebIDL §3.7.4 规定
  « @@toStringTag »（gOPD 同键 configurable:true 面已对齐）。

## 刀形（part05.js 三站点，+34/−0 行）

1. `_zwFilterByTagNameNS` 主循环枚举源空洞守卫（~21014）：条目元素性预检
  （`__zwSelector`/`__zwHandle`/`nodeType===1`），非元素条目 continue——
  `'*'` 快道既有口径推广到全路径。空洞写入者未定谳（FIXME 见下）。
2. `_zwChildLookup37` 名读回退 `_zwNameOf37`（~8320）：`getAttribute('name')`
  空时 gOPD own 槽兜底（child wrapper 的 routed accessor `_k122Slot` 面两处
  名读（tag 扫描＋iframe 扫描）共用）。
3. NPO `ownKeys` 24082：`[]` → `[Symbol.toStringTag]`（gPN 过滤 symbol 后仍
  `[]`，for-in/JSON 面零漂移；for-in 原型链枚举回归钉 `forinProtoKeys`）。

## 定谳链（探针考古，probe 页批前全删）

- crash 链复刻：zz-k191-real 13 子测逐条按真页顺序复刻，SCRIPTAUDIT
  `gETB.len=4 slot1=HOLE dScripts.len=4 slot1=HOLE qSA=4`，token 探针证 transport
  不剥 undefined（`T1=undefined/undefined` 原样打印）。
- **for-in 空洞定谳＝既有 churn 依赖缺陷，非 Fix3 回归**：zz-k191-forin 六臂
  （idx0/a10/both/objproto/named-form/干净）全臂干净枚举；real 页 13 子测语境
  fi=["0",⟨hole⟩,"removeEventListener","dispatchEvent","a"]（JSON null＝undefined
  空洞渲染）；**A/B：临时回退 ownKeys→[] 重建（bin b30e52eb）复跑 real 页，
  fi 空洞与 SCRIPTAUDIT 双洞俱在**→ 与 gETB/document.scripts slot-1 空洞同族，
  需重 iframe churn 语境（12 轮建删），静态全量扫描
  （_zwDocAllElements/_zwFilterByTagNameNS/_zwGateDeliveredScripts/
  _zwUpgradeTagEnumIdentity/_zwMakeCollection/_zwMakeHTMLCollection/
  _zwHCLiveInvalidate/replace/sort）未定位写入者。
- Fix2 验证：C-lookup `wp.a=[object Element]`、`hasA=true`、`gOPDa=object`。
- Fix3 验证：`ownKsymLen=1 isTag=true`；LPO 四页 solo 与 webidl 锚恒等
  （OwnPropertyKeys 5P/0F／GetOwnProperty 3P/0F／Set 11P/0F／DefineOwnProperty
  2P/2F＝k178 V8 Proxy 不变量天花板既有）。

## 真面 solo（k191 终版 bin）

13 行 **6P/7F**（P＝SetPrototypeOf/PreventExtensions/gOPD-vis/DefineOwn/
HasProperty/Set-proto；F＝GetOwnProperty／Get／Get-vis／Set-direct／
Reflect.set／Delete／OwnPropertyKeys）。7F 与 k190 真面 F 集**逐行恒等**
（零 outcome 迁移）；消息面从 crash 消息（'src' TypeError）换为真断言消息
（Fix1 解除报错路径 crash）＝后续刀面可读残池。

## 残池（7F 逐面挂账，后续刀面）

| 子测 | 面定谳 | 归域 |
| --- | --- | --- |
| [[GetOwnProperty]] | indexed desc：嵌套 iframe contentWindow 未接线（FACE-A） | k183 挂账域（iframe realm 基建） |
| [[Get]] | 子窗名查找在 churn 语境 miss（formNameAttr=null 同族疑似空洞族）＋共享 realm 污染 | 空洞族 FIXME＋k183 |
| [[Get]] (vis) | 污染臂（Object.prototype.a={} / [0]=20 遮蔽）＝共享 realm 无 per-iframe realm | k183 |
| [[Set]] (direct) | named prop 直写滞留 10（set trap 不抛 TypeError） | 后续刀面 |
| [[Set]] (Reflect.set) | set trap 未知键不透传原型链 setter（t11.5 rs-b-false） | 后续刀面 |
| [[Delete]] | 待真消息复判（本刀后消息已换真断言） | 后续刀面 |
| [[OwnPropertyKeys]] | for-in 空洞（见上） | 空洞族 FIXME |

## FIXME（空洞写入者 RCA，接 k190 同族挂账）

- `__zw_timers` 队列 `[0]=hole`（k190 定谳，写入者未明）
- gETB('script')/document.scripts 交付集合 slot 1（本刀 SCRIPTAUDIT 实证）
- for-in over NPO 原型链枚举键表（重 churn 语境；A/B 排除 Fix3）
- 子 doc form `getAttribute('name')` churn 语境 null（同族疑似，未定谳）

## 批程判读（bin 57bd6a3f 全程冻结；锚＝k189rv-b 双腿日志）

批 flock /tmp/k191-legs.lock 发射 20:35:19Z pid 299535，HEAD `8c2a39898` 域，源码冻结
md5 part05 `97e79f44`/part238 `a0ecec7f`/bridge_tests `b2b7f399`；bin 四照会三腿全程
`57bd6a3f18d29a770bc1bd6890120070` 冻结（BEFORE/MID1/MID2/AFTER）。判读＝python
Counter 多重集差（k190 方法学在档）。锚＝k189rv-b 双腿日志（当前推送域含 k176
+2F/+1T dom 足迹的权威锚）。

- **webidl**（10s，rc=1＝runner 原生 F 行传递只留痕）：443P/11F，全行多重集
  **REMOVED=0/ADDED=0**（454 行逐键恒等）＝真面 F 集与 k190 逐行恒等的批级确认
  （本刀零 outcome 迁移，消息面换真断言消息）。
- **dom**（11.2min）：60,190P/3F/4T → **60,274P/3F/5T**。真 F 双向**零迁移**
  （REMOVED=0/ADDED 内零 F 行）；ΔP+84 全落 Range-mutations dataChange +68 /
  replaceData +16 截断回摆带既有噪声族（k190 ΔP+335 同族）；T+1 =
  interface-objects 整页 Timeout＝既有 wobble——页内 23 子测行全在案零丢失，
  同 bin solo 复跑 23P/0F/0T＝wobble 归因闭合（历史 tally 8 例 ~13% 基线）。
- **runner bin 单测**（--compile-first）：**330P/0F/76I** rc=0 与锚恒等（本刀钉面
  在 engine crate 不入此腿＝计数恒等预期内）。
- **englib**（--compile-first）：**4609P/5F**＝k189 换基复验 4608P（含上游
  R5467 +6）+1 本刀钉；5F 逐名恒等五预存红（r138/t54/r41/r2979/wc_m1），
  钉 `test_npo_ownkeys_childname_holeguard_k191_pins` ok。
- fmt `--all -- --check` RC=0。


## 常驻钉（part238_k191_npo_pins.rs，一测三面）

ownKTag/ownKTagDesc（ownKeys＝« @@toStringTag »＋gOPD configurable）/gPNEmpty/
keysEmpty/forinProtoKeys（干净语境 for-in 原型链枚举面）＋childNameLookup/
childNamedImg（子 doc IDL name 赋值 wp.a/wp.pic 元素恒等；子 doc iframe 索引名
不钉——FACE-A 接线后补钉）＋getElemByTagSmoke（gETB/document.scripts 常规路径
零空洞冒烟）。
