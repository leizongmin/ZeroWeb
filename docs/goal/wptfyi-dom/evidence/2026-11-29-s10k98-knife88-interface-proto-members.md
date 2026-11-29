# 刀88 收账：接口原型成员挂载＝tw/ni 原型接线＋DocumentType.prototype 七成员规范形（s10k98，2026-11-29）

刀体两文件：`crates/engine/src/js_dom_shim/part06.js`（+13：_makeNodeWalker 尾原型接线）＋`crates/engine/src/js_dom_shim/part16-interface-proto.js`（+84：DocumentType.prototype 挂载段＋刀80 accessor set 清除）。判读域二进制（release runner）：`5e3322876128e04bc47b9f114db930f3`。

## 根因（刀87 mask 残面）

刀87 `_zwIdlOwnMask`（Proxy getOwnPropertyDescriptor trap 伪装非 own）后 idlharness 第三段断言在**原型链**上找 desc：

- **tw/ni readonly 6 行**（battery chain87 ADDED=6）：`assert_readonly` 沿链查 accessor desc——walker/iterator 字面量原型恒 Object.prototype、刀80 accessor 挂在 TreeWalker.prototype/NodeIterator.prototype 上但**实例未接线**→沿链无 desc「could not find a descriptor」。
- **DocumentType enumerable 14 行**（solo 域 any 7＋win 7）：R128 占位 prototype 是空壳（Object.create(Node.prototype) 无接口成员）→「property should be enumerable」无 desc 可断。
- **刀80 accessor set 落槽形冲突**：_k80DefAcc desc.set 恒函数（旧形态写降级面）——assert_readonly 对 accessor 断言 `desc.set === undefined`，set 存在即「accessor with a [[Set]] attribute cannot test readonly-ness」Fail。

## 刀面

1. **_makeNodeWalker 尾原型接线**（mask 重指前）：`Object.setPrototypeOf(walker, (isTreeWalker ? TreeWalker : NodeIterator).prototype)`——沿链命中刀80 accessor；顺带修 instanceof 面（tw/ni「must be primary interface」2 行翻绿）。
2. **DocumentType.prototype 七成员规范形**（part16 刀88 段，重定义覆盖刀80/泛化臂既有挂载）：
   - 3 accessor（name/publicId/systemId）：`{get, set: undefined, enumerable: true, configurable: true}`——getter `this instanceof DocumentType` 校验（非实例含 proto 自身/原始值/异型对象一律 TypeError：idlharness「calling getter on wrong object type must throw」）＋命名形 `"get name"`（「getter must have the name」断言）。
   - 4 mixin 操作（before/after/replaceWith/remove）：data function `{writable: true, enumerable: true, configurable: true}`＋显式 `.name`（匿名 value 槽不推断 name，断言「property has wrong .name」）＋length 0=minOverloadLength；体内转发 `this[op]`——属性查找 own 优先、mask 只遮 gOPD 不遮 get，真实调用仍走实例闭包（探针 removeWorks=true）。
3. **tw/ni 五成员 set→undefined**（root/whatToShow/filter/referenceNode/pointerBeforeReferenceNode）：实例写路径由 own get-only accessor 承担（sloppy 静默丢弃＝spec readonly），原型 set 必须缺位。

## 探针迭代（zz-k88-probe.html 三版，跑后已删）

v1：原型接线 ✓（protoIsTP/inst=true）但 roDesc set=function（刀80 落槽形）＋DT desc enum=false（刀80/泛化臂已挂 name，`in` 守卫拦了新挂载）→ 改重定义覆盖形。v2：roDesc set=undefined ✓／DT enum=true ✓／protoRead=TypeError ✓／opDesc len=0 ✓／removeWorks=true ✓，但 idlharness 推进到下一断言层——「getter on wrong object type must throw」（guard 只挡 proto 同一性）＋「wrong .name expected remove got value」。v3：instanceof 判定＋显式 name/get-name 命名后 any 页 DT 7 行全翻。

## solo 判读（两页 idlharness any＋window，bin `5e332287…`）

- F 1242→**1226：ADDED=0 / REMOVED=16**（DocumentType 14 全翻残 0＋tw/ni primary interface 2）。

## 电池 chain88（11:50:08–12:06:20Z，16.2min；四腿 md5_pre==md5_post 恒等 `5e332287…`；CHAIN88-EXIT=0）

- san 773P/5F/0T：计数恒等。
- dom **59,459P/1,236F/3T**：F 名册 comm **ADDED=0 / REMOVED=22**——构成＝idlharness.any 7＋window?exclude 9（DocumentType 14＋primary 2 的电池域分布）＋traversal/NodeIterator 3＋TreeWalker-basic 3（**readonly 6 行全翻**）；T 名册逐页恒等（3 页集）；ΔP +37 逐页闭合＝翻面 +22（页分布与 REMOVED 逐页吻合：window?exclude +9/any +7/traversal +3×2）＋Range 截断带 +15（±150 已知振荡族，刀83 −362/84 +606/85 −59/86 −127/87 +171 同族）＝零未知页。
- tt 2,288P/14F/18T：F/T 名册逐行恒等。
- ref：Layout 521/521＋Text 204/204＝725/725 恒等。

census：**+22 → 86,557，距 DC-3 ≥94,093＝7,536**（ΔF=−22 全真翻面；截断带 +15 不入）。

## 残面挂账（不闭）

- **刀89 候选＝own 遮蔽 mask 泛化**：Document/xmlDoc（136 行）＋element XML face（63）＋PI XML face（32）＋Attr（20）＋DOMImplementation（4）＋AbortSignal/Controller（4）——`_makeDetachedDocument` 巨厂包装安全性排查（Document 面 own ~57 挂载点、R128 类原型接线与树挂载身份面先行核对，DocumentType 重指形先例可直接套）。
- interface prototype 的 tw/ni readonly 6 行已闭；DocumentType enumerable 14 已闭；残 DocumentType 面仅剩 zero。
- too-few-args 229 行（操作 arity throw 面）；iface-proto 46；EventTarget 9；enumerable 598（R3046 钉不动）。
- classList（已 proxy 面 _classListProxy，7 行）独立刀位。
- XPathExpression `createExpression` Illegal invocation 4＋idl_test setup 2（obj-eval 族残余）。
