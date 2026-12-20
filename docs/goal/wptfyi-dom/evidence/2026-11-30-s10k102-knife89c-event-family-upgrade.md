# 刀89-C：Event/CustomEvent/EventTarget 访问器升级（B 档第 2 波）——写点×接收者全谱审计预注册（s10k102）

日期：2026-11-30 ｜ 前序：刀89-B（5a583511d 收账＋r3046 钉订正 6af0fa2eb） ｜ 状态：**已实现、电池四腿＋Rust 钉门全绿、待提交**（v9 终态：dom ADDED=0／san/tt/ref 恒等／solo 五点恒等 1892P/777F／钉门 4397P/5F 恰基线五红／t8k_websocket 6 绿）

## 审计定谳（全谱）

### 升级面（IDL 表实证）

- **EventTarget：零升级面**——`a: []`（part16-idl-table.js:10），无访问器成员；操作面 Wave1 已全量开放（_defOp e:true）。`_k89EnumFalse` 中 EventTarget 项 inert（_defAcc 按 a-list 迭代，无项可挂）。**Wave2 留档三接口中 EventTarget 实际已完结**。
- **Event：13 访问器**（type/target/srcElement/currentTarget/eventPhase/cancelBubble/bubbles/cancelable/returnValue/defaultPrevented/composed/isTrusted/timeStamp）＋5 操作（Wave1 已翻）。其中 **srcElement/returnValue/cancelBubble 由 part05 R138 预挂**（enumerable:false 非 spec 形）——part16 `_defAcc` `name in proto` 守卫跳过，**升级必须动 R138 挂载点**，仅删 _k89EnumFalse 不够。
- **CustomEvent：1 访问器**（detail readonly）——part16 泛化臂挂载，随表升级。

### idlharness 断言链（corpus idlharness.js do_interface_attribute_asserts :3033 逐条核对）

enumerable:true → configurable:true（非 unforgeable）→ typeof get==='function' → **get.call({}) throw TypeError**（instanceof guard 必要）→ get.length===0 → get.name==='get X' → readonly: **set===undefined**；writable（cancelBubble/returnValue）: set 函数＋set.call({}) throw＋length 1＋name 'set X'。与 89A 升级形逐条同构——_defAcc 升级形全部满足。

### instanceof guard 可证安全（本刀关键论证）

`_upgrade` guard 触发 ⟺ `!(receiver instanceof Event)`。**可达即安全**：receiver 能经原型链查找到达 Event.prototype 上的访问器 ⟹ shim Event.prototype 在其 [[Prototype]] 链 ⟹ `instanceof Event` 恒 true（instanceof 定义即沿链找 ctor.prototype）。guard 只可能对链不可达对象触发——而链不可达对象**永远调不到本访问器**（查找同一条链）。例外面核查：`globalThis.Event.prototype =` 重赋全 shim grep 零命中（仅 TrackEvent.prototype 自身重赋，异对象）＝无 stale-chain 窗。结论：guard 对全部真实 receiver 惰性，仅 idlharness `desc.get.call({})` 异型测试命中——恰为 spec 形。

### 写点迁移面（全谱 census，~85 处）

| 域 | 位 | receiver 形 | 迁移 |
|---|---|---|---|
| dispatch 引擎 ×6 函数 | part01b:165/172、part02:6148-6212、part03:1428/20331-41/21806/21912/26111-26298/29469-29527、part05:5146/7066、part06:23/700-782/18636/26925-35/27099 | 泛型（slot 产物/native 实例/plain 伪事件） | **helper** `_zwEvSetM(ev,name,v)`（slot 写槽；无槽 own defineProperty——与 legacy setter fallthrough 终态逐字节同形） |
| initEvent | part05:19310-13（type/bubbles/cancelable） | slot 产物（入口已有 instanceof 守卫） | helper（slot 路径） |
| initCustomEvent | part05:19498 区 | 同上 | helper |
| CustomEvent 构造器 detail 补 null | part05:19468 | slot 产物 | helper（slot detail 键存在） |
| IDB 工厂 | part02:13141-13156（target/currentTarget/bubbles/cancelable/defaultPrevented＋preventDefault defaultPrevented） | 无槽实例（own 物化形） | own defineProperty 直落（legacy 无槽路径 `!writable→_slot`／fallthrough 终态同形） |
| native 子类型构造器域 | part05:19832/19854（composed）、19943/19956（detail）、20236/20599（defaultPrevented）等 | native V8 实例 | 逐位核 receiver 后 own defineProperty；`defaultPrevented` 写位今日已为 legacy _slot own 直写终态＝迁移保形 |
| isTrusted 写位 ×3 | part01:1971/part02:7076/part03:22302 | _makeEvent 产物（own isTrusted 字面量先行） | **不迁移**（own 遮蔽，升级不触及） |
| defaultPrevented 泛写位 | part02:8933 等 | slot 产物 | **不迁移**（今日 legacy 已静默丢〔键不在槽〕，升级 set:undefined 同为丢＝语义恒） |

### 语义保持论证

legacy setter 无槽路径终态＝own 数据属性（{w:true,e:true,c:true}，plain 赋值/`_slot` 直落同形）；helper own 臂 defineProperty 同描述符＝逐字节同终态。slot 路径＝`_d[name]=v`，helper 原样。defaultPrevented/srcElement 键不在槽＝legacy 今日已静默丢，升级不改变。getter 槽优先读路径（含 srcElement→target/defaultPrevented→_defaultPrevented 特化）不动。

## 预期（solo 判读域＝idlharness 两页）

- 翻面：Event 13＋CustomEvent detail＝14 属性 test/页 ×2 页；前提＝R138 三访问器升级形正确（否则 srcElement/returnValue/cancelBubble 翻 enumerable 仍死于深层断言）。
- 深层风险点：cancelBubble/returnValue writable set name/length/wrong-object throw（R138 新形须含 guard＋SetFunctionName）；detail getter wrong-object throw（instanceof CustomEvent——CustomEvent 产物链 ev→CustomEvent.prototype→Event.prototype ✓；slot 产物 instanceof CustomEvent ✓）。
- 总测试数 2,669 恒等预期；ADDED=0 红线（事件全族 dispatch 行为面不得动）。

## 实现实录（2026-11-30 判读收口）

### 发现 1：script-sandbox 变换层 shorthand accessor 缺陷（15 假红根因，独立刀位挂账）

R138 首版用 object literal accessor shorthand（`get returnValue() {...}`）——solo 首射 15 行
"must inherit property with the proper type" 假红。探针链（zz-k89c-probe.html probe4/5，
assert_true(false, dump) 携带 ground truth——WPT runner 丢弃 Pass 消息，先例已入 memory）定谳：
**变换层把 accessor shorthand 解析成数据属性 `p = <立即求值 body>`**（keys='p|configurable|
enumerable'、typeofP=number、get:NONE、writable:false）→ defineProperty 收到无 get/set 键描述符
→ 三访问器变 value:undefined 数据形。shim 经「子文档合并体」同管线同染。修复：**explicit
`get: function(){}` 形 ＋ 事后 Object.defineProperty(getter,'name',{value:'get X'})**（刀88
_defAcc 既有先例）。注意 V8 对 `{get: function(){}}` 匿名函数属性位推断 .name='get'（ES2015
SetFunctionName），探针解析勿误判为第三供给面。**页面 JS 兼容性波及面待评估，独立挂账**。

### 发现 2：_handled 名单绕过（9+3 访问器静默不升级）

`_handled`（part16-idl-proto.js:37）＝`{Node:1, Event:1, NodeIterator:1, NodeList:1}`：泛化臂
`_defAcc` 对这四接口整体跳过，`_k89EnumFalse` 删 Event 键出档后**泛化臂根本不执行**（成员由
lead 文件 part16-interface-proto.js `_k80DefAcc` legacy 形挂载）。Event 升级必须走 lead 文件
**覆盖重定义段**（刀89-A NodeIterator 段同构）：读旧 desc → 已升级幂等跳过 → getter 包旧
get＋instanceof 守卫＋规范命名 → writable 包旧 set，readonly set:undefined。

### 极性订正（solo4 假绿暴露）

solo4（1886P/783F、ADDED=0）暴露 type/bubbles/cancelable 三名不翻面，失败消息
"setter must be undefined for readonly attributes"——idl-table a-list 旗标语义核实：
`[name, flag1, flag2]` 中 **flag1=1＝readonly**（dom.idl：type/bubbles/cancelable 均 readonly；
cancelBubble/returnValue flag=0 writable）。刀89-C 首版 `_k89EvAcc` 极性写反（三名标 writable
保留 setter）→ 订正为 9 访问器全 readonly（set:undefined）。

### 写点迁移（24 处，两批）

- 首批 83 处 readonly 写点（type/target/currentTarget/eventPhase/defaultPrevented/composed/
  timeStamp/detail 槽键）→ `_zwEvSetM`（part03 helper：slot 写槽；无槽 own defineProperty
  {w:true,e:true,c:true}＝legacy fallthrough 终态同形）。solo3 判读 ADDED=0＝恒等证明。
- 极性订正后二批 24 处 writable 面写点补迁（set:undefined 后 plain 写静默丢——非严格模式
  赋值静默忽略，与 Chrome sloppy 语义同形；strict 模式赋值 throw TypeError＝readonly IDL
  正确形态）：part05 initEvent/initCustomEvent/initStorageEvent/initMessageEvent/initTextEvent/
  CustomEvent ctor detail ×14（/tmp/k89c-migrate2.py 行号+子串双断言）；part02 IDB factory/
  _zwIDBRequestHostError/_constraintError/dispatch ×8；part06 SSE/WS `_dispatch` 归一化
  重赋 `ev.type = type` ×2（own-prop 遮蔽原型 getter 虽当前观察恒等，但会令后续槽回写不可见，
  同迁移类收编）。不迁：part01b:1608/2394（CryptoKey）、part01:7847（Response.type）非 event；
  part06:22772 泛型 Event 无 detail accessor；isTrusted own 面不触及。

### 批三：dispatch 引擎 target/currentTarget 全谱补迁（电池捕获 solo 盲区）

电池首射（批二二进制）dom 腿 **ADDED=89** 全聚 dom/events dispatch 行为族（Event-dispatch-click
activation、bubbles 链 targets[0]=null、defaultPrevented/returnValue、no-focus click 零事件）；
k89b-v4 基线同页 33P/0F＝真回归。定谳：**批一只迁了 part03 的 srcElement/eventPhase 写站
（20 站），target/currentTarget plain 写全数漏迁**（审计表写了「dispatch 引擎 ×6 函数
part03:20331/21806/26111-26298/29469-29527 → helper」但批一脚本站点清单未落全）——极性订正后
这些 plain 赋值命中 get-only accessor 静默丢（sloppy 模式不建 own prop）→ dispatch 全程
currentTarget=null、retargeting 断裂。solo idlharness 探不到（unset null 恰合多数断言期望）＝
**solo 结构性盲区，行为面必须电池覆盖**。

批三 46 站（/tmp/k89c-migrate3.py 行号+子串双断言）：part03 ×27（XHRUpload dispatchEvent、
主 dispatch 循环 currentTarget=ctx、window 通道 target、coalesced 克隆回填、retarget 域、
dispatch 末复位 ×3、s8 shadow 域 ×10、window 视图域、本地 doc dispatchEvent）；part02 ×18
（IDB/WS error 事件 bubbles/cancelable 对，_zwIDBEvent 无槽产物＝helper own 臂同 legacy
fallthrough 终态）；part05 ×1（initEvent defaultPrevented=false，批二漏）。残留 census 17 行
全数非 event 接收者（PerformanceEventTiming/MutationRecord/ObserverEntry/KeyframeEffect
timing/PI 节点/内部 slot）＝分类关闭。

### 判读（solo6 vs solo4，idlharness 三 variant 页）

- **P=1892 F=777 T=2,669 恒等**；**ADDED=0（红线）**；REMOVED=恰 6 行＝type/bubbles/
  cancelable ×（any.js＋window?exclude=Node）——readonly 极性翻面精确闭环。
- 判读器陷阱：F4 名册首提取时变体后缀（`?exclude=Node`）被剥离产生 637/643 假对换——按
  原始日志同式重提取后 comm 收敛 6/0。判读先例入 memory：**页名变体后缀在跨轮 comm 前必须
  核双侧页名分布**。
- 漂移中性核：`?include=Node :: idl_test setup` 的 "Illegal invocation" 失败消息 solo4/solo6
  字节恒等（既有红，非本刀引入）。
- san 腿（先行完成）：773P/5F、ADDED=0/REMOVED=0 vs 刀89-B v4（/tmp/k89b-v4-F-san.s）。
- 电池 dom/tt/ref 腿＋Rust 钉门判读续记于本节尾。

### 发射纪律执行记录

solo5 首射发现二进制 mtime（00:46:40）早于源码编辑（00:49）＝陈旧字节——include_str! 编译期
嵌入，改 .js 后必须经 make 入口（zero-wpt-runner-release 依赖）重建。part06 两行收编在首次
make 发射后落盘＝在飞批可能吃混合字节（门禁批冻结先于发射教训复现）→ TaskStop 杀链＋/proc
fd 穷举验尸＋重冻 md5＋换新日志名（solo6）重射。电池发射冻结＝/tmp/k89c-v6-src.md5 七文件
恒等、BIN_MD5=a96656a8（缓存二进制＝solo6 同字节 build-anchored 绑定）。

### 电池 v7 判读：dom 腿 ADDED=63 ＝ solo 结构性盲区第二击（原生 V8 模板实例）

电池四腿（/tmp/k89c-v7-launch.log，BIN_MD5=d065be05896723ec6079ba31c32cccf4）：san/tt/ref 对
k89b-v4 恒等（san 5F/tt 14F 名册 comm 零差、ref 559/112/54 failed=0），solo7 P/F=1892/777
恒等——但 **dom 腿 ADDED=63**：Event-dispatch-click ×24、Event-subclasses-constructors ×12、
Document-createEvent ×9、EventTarget-dispatchEvent ×3、Event-timestamp/init/redispatch 等
×15。失败形状两类：`bubbles property should be false but got undefined`／`type should be
initialized to empty string but got undefined`（原生构造实例读 undefined）＋
`Argument 1 is not of type 'Event'`（消息源 part05:19331 `_zwDispatchGuard` 的
`typeof event.type !== 'string'` 拒收）。

**根因 2 定谳（两次 stash A/B ＋ probe10 全量 gOPN/gOPD dump）**：默认 runner 路径的
MouseEvent/KeyboardEvent 由 Rust 原生 V8 模板构造（event.rs build_and_register，非仅
ZW_NATIVE_DOM），`set_event_init`（event.rs:270-314）用 `obj.set()`（**[[Set]] 原型链语义**）
安装 type/bubbles/cancelable/composed/target/currentTarget/eventPhase/defaultPrevented/
timeStamp 9 名——刀89-C 把 Event.prototype 同名访问器升级为 set:undefined 后，[[Set]] 命中
get-only accessor **静默失败不建 own** → 原生实例丢全部 9 字段 → dispatch 守卫拒收。HEAD 臂
legacy setter（set=fn）无槽分支 defineProperty own ＝字段在（gOPN(m) 9 名 own DATA
w=true,e=true）。丢名集恰＝刀89-C 9 访问器（isTrusted/detail/坐标族保留——无链上 accessor），
完全吻合 [[Set]] 原型链命中模型。solo（idlharness）探不到＝unset undefined/null 恰合
must-inherit 期望，**电池行为页是唯一暴露面**（与批一漏网同构的结构性盲区）。

**修复（event.rs set_event_init）**：9 名改 `v8::PropertyDescriptor::new_from_value_writable`
＋显式 `set_enumerable/set_configurable(true)`（构造器实测默认 e/c=false——probe10 gOPD
e=false 实证后订正）＝own data {w,e,c 全 true}，与 HEAD legacy setter 终态逐字节同形；
srcElement/isTrusted 保持 obj.set（srcElement 经 R138 getter-only accessor [[Set]] 静默丢
＝HEAD 形、isTrusted 无链上 accessor 直建 own＝HEAD 形）。dispatch 期覆写（Rust
dispatch_event_impl / shim _zwEvSetM）沿用 [[Set]] 命中自身 own data ＝无需改动。6 构造器
（Event/CustomEvent/Focus/Error 等族）同函数覆盖。**复验**：probe10 gOPN 恢复 9 名 own、
gOPD(m,type)=DATA:"click",w=true,e=true 与 HEAD 臂逐字节恒等；probe8 行为面（m.type="click"、
dispatch(m)=OK、ce.type=""）与 HEAD 臂逐项恒等，唯一差异 EP.type set=fn,e=false →
set=undef,e=true ＝刀89-C 目标改动本身。

### 钉门暴露第三断层：_zwEvSetM 跨域 ReferenceError（part06 WS 域）

修复后钉门（test-guard --compile-first cargo test -p zero-engine --lib）**4392P/10F——比基线
多 5 红**（t8k_websocket_* 全族）。stash A/B 二分（HEAD event.rs ＋ 现 shim 字节仍 5 红）
＝shim 责任非修复回归。逐层插桩（pending key 推进 ws1-2→ws1-3 ＝ wire 被 resolve 消费后
handleWire 抛；构造面探针 blob:4/me:message 全绿＝构造无断）→ pump catch 露异常：
**"_zwEvSetM is not defined"**。

根因：`_zwEvSetM` 是 part03 某 IIFE 局部 function——part06（WS/SSE/MSE/fullscreen/
visibilitychange ×8）与 part01b（script-event 派发 ×2）调用点位于**别的嵌套域**，词法不可见；
part05（initEvent 等）调用点与定义同域可见 ＝电池 dom 腿绿、WS 钉门红的分裂面。「同包大 IIFE
假设」被实测推翻（文件 closers 计数：part01-05 全 0、part06=1 的计数是嵌套变体伪像）。泵
try/catch 吞异常 ＝ 页面零错误静默断链。

**修复（单点收口）**：part03 定义处 `globalThis._zwEvSetM = _zwEvSetM;`（__zwMakeTrustedEvent
同款先例）——可见域走词法绑定、不可见域走全局查找，裸标识符调用点零改动全域收口。

**复验**：t8k_websocket 6 测试全绿；钉门全量 **4397P/5F＝恰基线五红**（xpath_r2981/
event_r138/t8g_npo/treewalker_r41/wc_m1_ce_reactions），零新红。诊断插桩（part06 pump catch、
part45.rs 三处 dbg）全部还原（part45.rs diff 清零）。电池 v9（含暴露行的 shim 字节，
part03=e320c16af2d1a513428ad0c764459bee）重射判读续记于本节尾。

### 判读终态（v9，/tmp/k89c-v9-launch.log 18:24:00Z done）

- **solo9：P=1892 F=777 恒等**（solo4/6/7/8/9 五点恒等）；REMOVED=6（any.js＋
  window?exclude=Node 的 type/bubbles/cancelable）readonly 极性翻面精确闭环。
- **dom：ADDED=0（红线）** vs k89b-v4（/tmp/k89c-v9-add-dom.s 空）；REMOVED=31＝
  idlharness.any.js 13＋window?exclude=Node 13（刀89-C+修复规范形增益）＋zz-k89b2b/2c
  上刀探针语料差 5（探针页已删，基线名册含旧探针）；v7 的 63 ADDED 全数回收（v8 comm
  页族分解 9+24+12+3+15 逐页对合）。
- san：5F 名册 comm 零差；tt：14F 名册 comm 零差；ref：559/112/54 failed=0 汇总恒等。
- Rust 钉门：**4397P/5F＝恰基线五红**（xpath_r2981/event_r138/t8g_npo/treewalker_r41/
  wc_m1_ce_reactions），t8k_websocket 6 测试全绿。
- 组包终验：combined 10.7MB node --check 通过；cargo fmt --check 零差。

### 判读器陷阱记录（本轮新增）

- PropertyDescriptor 默认旗标：v8 crate `new_from_value_writable` 构造器 enumerable/
  configurable **默认 false**（头文件注释与 C++ 实测不符）——own 对齐 HEAD 终态必须显式
  set_enumerable/set_configurable(true)，probe10 gOPD e=false 实证后才定。
- 跨文件 IIFE 词法域：32 part 拼接后顶层 `function` 声明非全局——嵌套 IIFE 内的局部
  helper（`  function _zwEvSetM` 2 空格缩进）对其他嵌套域不可见；「文件 closers 计数」
  （part01-05 全 0、part06=1）是嵌套变体伪像，不可作同域判据。跨域 helper 一律
  globalThis 暴露（先例 __zwMakeTrustedEvent / _zwCookieSetFromWs）。
- 泵/回调 try/catch 吞异常＝页面零错误静默断链，JS 行为断裂排查优先级：pending 表
  key 推进（消费与否）→ 构造面独立探针（构造 vs 派发二分）→ catch 露异常消息。

状态行更新：**已实现、四腿＋钉门全绿、待提交**。
