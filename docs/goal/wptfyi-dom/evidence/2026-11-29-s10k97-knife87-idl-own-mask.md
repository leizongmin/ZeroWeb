# 刀87 收账：IDL 实例 own 遮蔽伪装＝四工厂 Proxy 包装净 −90F（s10k97b，2026-11-29）

刀体单文件：`crates/engine/src/js_dom_shim/part06.js`（+64/−12：`_zwIdlOwnMask` 工具＋四工厂包装点）。判读域二进制（release runner，amend 版 8c5b11742）：`6e7490be7cacf1cd6c1a979e9630b088`。

## 根因与刀形

assert_inherits（testharness.js）判定成员「应在原型链」用两条：`!object.hasOwnProperty(prop)`＋`prop in object`。shim 的 DocumentType×2（工厂＋主文档）/Range/TreeWalker·NodeIterator 四工厂以对象字面量直挂全部接口成员（own 遮蔽）→ 每成员报「property X found on object expected in prototype chain」（刀87 残池 solo 96 行）。成员重挂接口原型是真重构位（消费点全动超预算＝刀88+），本刀以 Proxy `getOwnPropertyDescriptor` trap 对包装时刻公开 own 名返 undefined 伪装非 own，其余 trap 全默认直穿（get/has/set/原型链零重写）。toString/valueOf/constructor 与 `_` 内部槽不 mask（walker.toString 是 branding own，R41 断言依赖；内部槽是 R191/R203 活性 getter 数据源）。

## 过程勘误（三笔）

1. **mask 表须 `Object.create(null)`**：首版普通 `{}` 读键沿原型链命中 `Object.prototype.toString` → toString 误入 mask 集（hasOwnProperty('toString') false 而 String(tw) 仍走 own branding，探针实证）→ 修正后 toString:true 保留。
2. **闭包身份分裂**：battery 首射（无重指版）ADDED=13——doctype 簇 7 行（remove/contains/isSameNode/cdp 的字面量方法闭包读裸 dt，树存 proxy，indexOf/恒等比较双身份分裂「self-comparison expected true got false」）＋tw/ni assert_readonly 6 行（mask 后 gOPD undefined「could not find a descriptor」）。修正＝四处包装改重指形 `dt = _zwIdlOwnMask(dt); return dt;`（闭包捕获变量槽非值，重指生效），ADDED 13→6；tw/ni readonly 6 行是 mask 后 assert_readonly 找不到 desc 的**本质残面**——真修＝接口原型挂 accessor desc（刀88：挂上后 assert_readonly 沿原型链找到＋assert_inherits 已被 mask 满足双过；选择 mask 而非 accessor-own 保留是净优：readonly 6F < inherits 9F）。
3. **停批整跑纪律**：首射电池（s10k97）tt 腿在飞时源码已改，tt/ref make 的 zero-wpt-runner-release 依赖会触发重编译＝混合二进制——按批中改源码纪律杀批（叶先 -9、cwd 归属核对）作废第一射，重指修复 amend 后以新日志名 s10k97b 重射。pull --rebase 冲突（css 流 987cf16eb 携带我第一射版 0a0e6819b）＝theirs（amend 版）解析，css 流对 part06 零独立改动、零字节丢失（diff 对账实证）。

## solo 判读（两页 idlharness any＋window，bin `6e7490be…`）

- F 1338→1242：**ADDED=0 / REMOVED=96**（重指修正后复跑恒等）。
- REMOVED 构成：Range 48＋Node 20＋TreeWalker 11＋NodeIterator 8＋AbstractRange 6＋DocumentType 3。
- 探针面：hasOwnProperty 全 false／in 全 true／instanceof DocumentType=true／String(tw)=[object TreeWalker]／Range toString 序列化正常／currentNode·referenceNode setter 穿透——行为零重写实证。
- 身份探针页（工厂 doctype contains/isSameNode/cdp＝0＋main contains/cdp＋range 行为＋walker 遍历）rc=0 全 Pass（跑后已删）。残挂账：主文档 doctype isSameNode 走 part16 路由自环 Illegal invocation（own 缺 isSameNode，刀88 接口原型真修域）。

## 电池 chain87-r2（11:00:33–11:16:52Z，16.3min；四腿 md5_pre==md5_post 恒等 `6e7490be…`；CHAIN87-EXIT=0）

- san 773P/5F/0T：计数恒等。
- dom **59,422P/1,258F/3T**：F 名册 comm **ADDED=6 / REMOVED=96**——REMOVED 集与 solo 域构成逐字节同族；ADDED=6 全为 tw/ni assert_readonly 已知残面（三页 traversal）。ΔP +261 逐页闭合＝翻面 +96（idlharness.window?exclude +76/?include +20）− ADDED 6（TreeWalker-basic −3/NodeIterator −3）＋ Range 截断带 +171（dataChange +93/replaceData +78，刀83 −362/刀84 +606/刀85 −59/刀86 −127 同族振荡）＝零未知页；T 名册逐页恒等（3 页集）。
- tt 2,288P/14F/18T：F/T 名册逐行恒等。
- ref：Layout 521/521＋Text 204/204＝725/725 恒等。

census：**+90 → 86,535，距 DC-3 ≥94,093＝7,558**（ΔF=−90＝REMOVED 96 全真翻面 − ADDED 6 残面；截断带 +171 不入）。

## 残面挂账（不闭）

- **刀88＝接口原型成员挂载真重构位**：①tw/ni accessor desc 挂 TreeWalker.prototype/NodeIterator.prototype（解 assert_readonly 6 行＋主文档 doctype isSameNode 路由自环）；②DocumentType 残 14 行「property should be enumerable」＝原型成员 enumerable:false 缺口；③Document/xmlDoc（136 行）＋element XML face（63）＋PI XML face（32）＋Attr（20）＋DOMImplementation（4）＋AbortSignal/Controller（4）own 遮蔽同款 mask 包装候选（`_makeDetachedDocument` 巨厂）。
- too-few-args 229 行（操作 arity throw 面）；iface-proto 46；EventTarget 9；enumerable 598（R3046 钉不动）。
- classList（已 proxy 面 _classListProxy，7 行）留独立刀位。
