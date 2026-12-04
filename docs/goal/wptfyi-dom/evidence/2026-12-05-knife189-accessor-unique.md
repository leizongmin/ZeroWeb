# 刀189 · attributes accessors 唯一函数对象 1F 清零（2026-12-05）

WPT `webidl/ecmascript-binding/attributes-accessors-unique-function-objects.html` 子测「For attributes, each copy of the accessor property has distinct built-in function objects for its getters and setters」1F：全窗口遍历 window 函数属性 → 接口原型 → accessor descriptor，get/set 函数对象两两 WeakMap 身份不得重复。WebIDL 每份 accessor 属性拷贝须有独立内建函数对象。https://webidl.spec.whatwg.org/#idl-attributes

## 根因（census 定谳）

钉面普查器（part237，sandbox 内同判据遍历）首跑 **1499 原型 / 3078 accessor 拷贝 / 恰 3 对重复**：

1. `Set.size:[[Get]]` ≡ `CustomStateSet.size:[[Get]]`——刀145 借成员设计把 `Object.getOwnPropertyDescriptor(Set.prototype,'size').get`（V8 原生 getter）直接挂 CustomStateSet.prototype own；借法本身是既定语义（receiver 持 [[SetData]] 槽），但 accessor 拷贝须独立函数对象（数据属性借用不在审计面，size 是唯一 accessor 借用点）。
2. ③ `Element.scrollTop:[[Get]]`/`[[Set]]` ≡ `Element.scrollLeft:[[Get]]`/`[[Set]]`——part03 `_zwScrlAccGet/_zwScrlAccSet` 双键共享同一函数对。

## 刀形

- **part03（scrollTop/scrollLeft，+12 行）**：四向各立独立包装函数（`_zwScrlTopGet/_zwScrlTopSet/_zwScrlLeftGet/_zwScrlLeftSet`）委托原共享实现，行为零变化。
- **part16-interface-proto（CustomStateSet size，+7 行）**：借来的原生 getter 先捕获，再包独立包装函数挂 own（`_k117CSSizeFn` 调 `_k117CSSizeGet.call(this)`）；`name` 经 defineProperty 保形 `'get size'`（WebIDL getter 命名，借法原名不回退）。

## 钉面（part237，~110 行）

普查器即常驻钉：同判据遍历（Function.prototype 起始 seenProtos、`Object.getOwnPropertyNames(prototype)` 全键 gOPD、get/set 双向入表）＋规模下限断言（protos≥50/accessors≥100 防枚举空转假绿）＋`dupCount:0` 绿门；红时 panic 消息携带全量重复位置清单（首跑 3 对全在案）。

## 验证链

判读锚＝k188 终局腿（推送域 f3b97d57c：webidl 436P/6F／dom 59773P（同提取器重算 59822）/2F/4T／englib 4601P/5F）：

- 钉 solo：dupCount 3→0（面数恒 1499/3078＝只换函数身份零增删），1P/0F。
- 靶页 solo：1P/0F rc=0 翻面。
- 拼接 shim node --check 34 chunks 过；fmt RC=0。
- **webidl 批腿（k189 单域，bin 6723f5d6）**：raw 463P/38F/0T——实域 REMOVED=1 恰靶／ADDED=0，ΔP=+1=−ΔF 闭合；zz-k190 探针页 8 页在飞污染（k190 席 solo 预研 window-named-properties，+33F/+26P，其通知自认「删除前勿发射批」，我 03:26 发射早于其删除——同 k186 判例账法，实域判定不受扰）。
- **dom 批腿**：60270P/2F/3T（锚同提取器 59822P/2F/4T）。真 F 双侧恒等 2 行（keypress-dispatch-crash 页行＋idlharness @@unscopables）；T 集＝锚 −deleteData（其通知自认 deleteData T wobble solo-clean——本腿该页超时解析整行消）＋replaceData/dataChange/cross-origin-named-access 三 T 双侧同；ΔP=+448 页级闭合＝deleteData 完成 +98＋replaceData +177＋dataChange +172 截断落位（全部 Range 双页截断/T-wobble 已知噪声族），零 F/T 回归＝REG=0。
- **englib 批腿**：4602P/5F＝锚 4601+part237 钉入册 +1，红集恰五预存（r138/t54/r41/r2979/wc_m1），钉绿。

## census

本刀 **+1**（webidl）。实测轨 fold 挂账顺延：k173 基 91,424 起，k176 ~133＋k177 +3＋k178 +12＋k179 +11＋k180 +8＋k181 +3＋k182 +2＋k183 +2＋k184 +1＋k185 +1＋k186 +1＋k187 +1＋k188 +2＋本刀 +1 并轨，下轮电池轮实测收账；DC-3 结论维持 s10k161 九腿判定。

## 推送域注记

k190 席（k187/k188 作者）已认领 window-named-properties 1F（整页行 solo 定谳＝拼接体单行栈 TypeError，解剖在飞）；残池余 djcr 2F（iframe realm 基建）＋lpo/DefineOwnProperty 2F（k178 V8 Proxy 不变量天花板）＋window-named-properties 1F（k190 在飞）。part237 文件号已被本刀占用，k190 钉面应取 part238（已落碰撞警告 /tmp/K189-WRITER-NOTICE.txt）。

## 换基复验补段（推送域 cdd47324a，04:06 复验批）

推送时发现上游增量 d68984618（wptfyi-html 流刀176 #5886 disabled 站，part03 +83 行同拼接体异 hunk）落在我批判读基（f3b97d57c＋k190 runner 前身）与推送域之间——按 k185/k187 判例跑三腿复验（HEAD cdd47324a，bin 21632230，锁 /tmp/k189rv-legs.lock）：

- **webidl（真域，zz-k190 探针已清零）**：443P/11F/0T。对 k189 批真域 comm＝REMOVED=1（window-named-properties 整页行）＋ADDED=7（该页 [[Delete]]/[[GetOwnProperty]]/[[Get]]×2/[[OwnPropertyKeys]]/[[Set]]×2 七子测真面解锁）＝**恰 k190 runner 刀交付注记「真面 7P/7F 十四行解锁」逐字互证，非回归非我域**；attributes-accessors-unique 行保持 P（本刀面在推送域稳定）。
- **englib**：4608P/5F＝+6 测试来自上游 R5467 流 engine 增量（paint r5467_viv_leaf_paint_glyphs +88 行等），红集恰五预存（r138/t54/r41/r2979/wc_m1），part237 钉绿。
- **dom**：60190P/3F/4T。**跨流 REG 发现**：ADDED F×2＝disabled 双页（刀176 域）——event-disabled-dynamic 整页 F 行+T 行、Event-dispatch-on-disabled-elements「Real clicks must not dispatch」子测 F；**solo 双页仲裁双确定性**（solo1 挂死 EXIT=2／solo2 8P/1F）＝非 wobble。归因分辨＝bin 基底对照：k189-b 批 bin 6723f5d6 已含 k190 runner 守卫而双页当时全过→同 runner 异 shim→**REG 源＝d68984618 shim station 非 k190 runner**。已落跨流发现通知 /tmp/K176-DOM-REG-FINDING.txt（刀176 对 dom 语料面在其验证窗外）。余漂移＝Range 双页截断带（dataChange 748→669 等）同前。本刀自面零机制交集不受扰。
- dom 语料锚注记：推送域起 dom 锚含 +2F/+1T 刀176 足迹，后续轮次勿误归因本流刀面。
