# s10k159 · 刀159 DOMException/QuotaExceededError WebIDL 规范形收口＝webidl 簇 A/B 214F 清零＋放大轨账面首越 DC-3 线（2026-12-04）

上轮（s10k156/s10k158）webidl 42 键 307F 库存归簇后，簇 B（DOMException 行为 30F）＋簇 A 中的 idlharness 接口面断言（常量描述符/attribute throw 语义/constructor-behavior）共享同一根因＝**runner 通道 DOMException 构造器非 WebIDL 规范形**。本轮定谳（勘验页 26 dump 实证）＝native `dom_bindings/dom_exception.rs` 为 R31 时代形态（own 实例属性＋赋值形描述符＋原型零 accessor／零常量／零 toStringTag／无 new 不抛）而 shim part01b.js 仅在 `!globalThis.DOMException` 时替补。修复＝native 侧整体重写为 interface object / interface prototype object 规范形＋shim QE 遮蔽臂补齐，**零 dom/TT/san 外溢**。

## 1. 归属勘验（勘验页 `zz-k159-de-probe.any.js`，判读后已删）

runner 通道旧二进制实证：`globalThis.DOMException`＝native 函数（赋值形 desc w=true e=true c=true）；`DOMException.prototype` own 键仅 `toString,constructor`（**零常量、零 accessor**）；实例 own＝`message,name,code,NOT_FOUND_ERR,stack`；`String(inst)`＝`[object Object]`（零 toStringTag）；无 new 调用**不抛**返实例（R31 语义）；`QuotaExceededError`＝**shim 发布**（native 无 QE），其 prototype 链在 native `DOMException.prototype`，实例读 `q.name`＝`Error`／`q.code`＝undefined（链上无供值）。

## 2. 刀形

**native `dom_bindings/dom_exception.rs` 重写**（V8 FunctionTemplate 规范形）：

- 实例状态改 **v8 Private 槽**（`DOMException#name/message/code`，页面不可见；Symbol 槽 shim 同构）——实例 own 属性集除 `stack`（挂账保留，净零）外为空（custom-bindings hasOwnProperty／idlharness must-inherit 面）。
- `name/message/code` 原型 **accessor-property 形**（`ObjectTemplate::set_accessor_property`，ES accessor 语义）：getter 为 FunctionTemplate 生成函数，receiver 经 `FunctionCallbackArguments::this()`。**关键坑＝v8 150.2 FFI 的 native data property 回调（`PropertyCallbackArguments`）只暴露 `holder()` 不暴露 receiver**——holder 是安装 accessor 的原型对象非实例，读不到 Private 槽，native data property 形结构性不可行，必须 accessor-property 形。
- 常量 25 名构造器/原型**双面** `{writable:false, enumerable:true, configurable:false}`（READ_ONLY|DONT_DELETE）——WPT dom/common.js getDomExceptionName 的 `for (prop in e)` 消费链由原型可枚举常量承担，实例不再 own 挂点（R209 死路径移除）。
- `@@toStringTag`（READ_ONLY|DONT_ENUM|DONT_DELETE）＝`String(inst)` `[object DOMException]`；无自有 toString 继承 `Error.prototype.toString`（"name: message" 经品牌门 getter 承担）。
- `read_only_prototype()`＝prototype 槽 `{w:false,e:false,c:false}`；constructor 双挂（原型 define_own_property DONT_ENUM）；构造器 `set_name`（R137）＋Error.prototype 链（R384）＋`length` 0。
- **无 new 调用抛 TypeError** `"Constructor DOMException requires 'new'"`（WebIDL 构造器语义；part01.rs:1957 旧钉「同 Error 语义返实例」随规范形翻面）。
- 全局发布 desc `{writable:true, enumerable:false, configurable:true}`（define_own_property DONT_ENUM，赋值形 enumerable 违规退役）。

**shim `part01b.js` 同刀同形**（QuickJS 通道/替补面）：v2 规范形已有（死会话遗产），本轮收尾＝①R209 own 挂点死路径移除（会被原型非可写常量静默截挡）＋`_ZW_DE_LEGACY_BY_CODE` 孤儿表删除；②**QE 三键遮蔽 accessor**——runner 通道 QE.prototype 链在 native DE.prototype（idlharness 继承链断言面不可改链），native accessor 品牌门（v8 Private）对 shim 构造器 JS Symbol 槽实例必抛 Illegal invocation（q.name/q.message/q.code 三读全炸），三键各挂同 desc 遮蔽 accessor 经本域 Symbol 槽供值。

## 3. 勘验页 26 dump 全过（新二进制）

global desc w=true **e=false** c=true；proto name/message/code `{get:fn, set:undefined, e:true, c:true}`；proto/ctor 常量 `{value:12, w:false, e:true, c:false}`；ctorSlot `{w:false,e:false,c:false}`；ctorLength `{0,w:false,e:false,c:true}`；noNew throw TypeError=true；instOwn＝**stack 单键**；instForIn＝stack+25 常量+name,message,code（getDomExceptionName 消费链在案）；instReads `NotFoundError|msg|8|NotFoundError: msg`；toStringTag `[object DOMException]`；ErrChain true|true；protoRead throw=true；QE `QuotaExceededError|req|5|22`（遮蔽前 `Error|req|5|undefined`）、qeOwn 空、noNew throw。

## 4. webidl solo 腿判读（对 k156 锚 135P/307F 四象限）

| 面 | 数 |
|---|---|
| 本腿 | **349P / 93F / 0T**（k156 锚 135P/307F/0T） |
| REMOVED | **214**（145 idlharness＋69 es-exceptions 族） |
| ADDED | **0** |
| ΔP | +214 == −ΔF 闭合＝零未解释残差 |

翻面构成＝idlharness 接口面（常量双面描述符/attribute accessor throw/constructor-behavior/existence）＋es-exceptions 族（DOMException-constants/DOMException-constructor-behavior/constructor-object/getter-throwing 等页）。

## 5. 残 93F 簇谱（挂账）

- 簇 C legacy-platform-object 44F 族（setter-argument 11／put-forwards 11／sequence-conversion 5／Set 5／DefineOwnProperty 4／OwnPropertyKeys 3／GetOwnProperty 2 等）——拦截语义域，非本刀。
- 簇 D cross-realm/原型 25F 族（global-object-implicit-this-value 7＋cross-realm 5／invalid-this-value-cross-realm 3／default-toJSON-cross-realm 2／global-immutable-prototype 1 等）。
- es-exceptions 碎尾：getter 函数名 3F（idlharness「getter must have the name 'get name'」＝accessor-property 生成函数名空串，可翻窄刀 159.1＝get_function 后 set_name）；`Error.isError(DE)` 1F（tc39 proposal-is-error／webidl#1421，须实例 [[ErrorData]]，v8 crate 公开 API 无 error-kind 标记面＝结构性挂账）；stack accessor 5F（Error.prototype.stack accessor 域，与 fill_instance stack 保留形成对挂账）；exceptions.html iframe 5F（iframe 环境面，非同刀）。

## 6. census（放大轨口径）

93,881（k158 基线）＋12（刀160 domparsing，先期入账）＋214（webidl 簇 A/B 翻面）＝ **94,107，首次越过 DC-3 校准线 ≥94,093**（余量 +14）。注记：DC-3 正式验收仍须「接入周跑全量对账」流程（goal doc DC-3 · 全量对账），本条为放大轨账面首越线时点记录；webidl worker 腿（8 源 dedicatedworker 分母）仍挂账未计。

## 7. 交叉腿与质量门（链式判读）

- **TT 腿**（EXIT_TT=2）：2897P/1F/16T，F/T 集对 k158 锚 comm=0＝零外溢。
- **san 腿**（EXIT_SAN=2）：773P/5F，F 集对 k158 锚 comm=0＝零外溢。
- **engine lib**（EXIT_ENG=101）：4551P/5F，失败集 {r138, t54, r41, r2979, wc_m1_ce_clone_initial_attr}。归因＝**全 HEAD 预存红集**：刀154/155/156（同日 2026-12-04，本刀之前的三连刀）master 台账均记录 `englib 4550→4551P/5F 失败集 {r138,t54,r41,r2979,wc_m1} 恒等`；本刀运行 P（4551）/F（5）/集（同名五测）三者全等——含本刀 diff 的树与不含的三连刀基线读数逐位一致＝本刀引擎面零回归（rc=101 为预存红集的预期形态，门判据是集恒等非 rc）。更早证据链：r138/r41/r2979 三测 k117d2/k117f/k140 三轮 HEAD 对照在案；t54 k117f stash A/B 定谳；wc_m1 家族 k117f 记旧成员 `wc_m1_ce_reactions_and_adopt` 转绿、现役红成员 `wc_m1_ce_clone_initial_attr`（c446329b9 引入）由刀154 期 f07f06fe6 merge 面带入账。worktree A/B 对照因此免跑。
- **webidl 腿**字节绑定注记：349P/93F 判读运行于 clippy 修复（useless_conversion 语义恒等 `.into()` 删除）前二进制；TT/san/engine/dom 四腿已运行于终版二进制（md5 ed70aff2614bad96）。终版 webidl 复跑见 §8。
- **dom 腿**（EXIT_DOM=2，06:56→07:06:45）：**60,229P/22F/3T** vs k129 锚 64,258P/79F/11T＝**ADDED 0**；REMOVED 57F＋8T 全部锚侧工件＝zz-k127-* 探针页 6 页（TIMING/FACE 探针，锚后代语料删除，携 −4,029 子测为 ΔP 主项）＋dom/interface-objects.html 整页 Timeout（既有 wobble ~13% 基线、solo 不复现形，锚轮中签非本侧）。本侧 22F＝{keypress 1＋idlharness any 11＋window 10}＝k155 修复后恒态构成逐键恒等（idlharness 21 存在性簇＝html 流 k129 移交域）＝**本刀 dom 面零漂移**。F 集提取 /tmp/k159-domf.s、/tmp/k159-domt.s（LC_ALL=C awk 双侧同式，首轮带前缀假对换已纠）。

## 8. 字节绑定与谱系（双席位并发）

- 判读二进制 md5 `ed70aff2614bad96`（06:54 构建，含本刀全量字节＝clippy 修复后终版）构建于 HEAD 2b04cd0af 树＋本刀脏区；兄弟席刀160 于 06:58:43–06:59:21 autostash-rebase 入驻（4f76382c7→8ca7c9992，改写仅 part15-positional.js＋docs，与本刀四文件 hunk 域不相交，pop 后内容恒等）。本刀提交基座＝8ca7c9992（另含 css k263＝css-parser/style-system 域）。
- 判读域（2b04cd0af＋本刀）与提交域（8ca7c9992＋本刀）差量＝刀160 part15（其台账自证 domparsing 电池 F 集恒等＋TT/dom/html 消费面零命中）＋css k263（css-parser/style-system 单测在案）——两者均与本刀 webidl 判读域零交集，复合树免重跑；dom 腿判读锚 k129（03:16）同先于 k160/k263，差量归因面＝本刀＋css k260-262 外溢，不含刀160 字节。
- 终版二进制 webidl 复跑（07:0X，ed70aff2614bad96）：**349P/93F/0T，F 集对首轮 comm=0 逐键恒等**＝clippy `.into()` 删除行为零漂移实证，判读字节绑定闭合（/tmp/k159f-final.s 对 /tmp/k159f-new.s）。

## 附：日志

`/tmp/k159-probe-new2.log`（勘验页 26 dump）；`/tmp/k159-leg-webidl.log`（webidl solo 腿）；链日志 `/tmp/k159-chain.log`；F 集提取 `/tmp/k159f-new.s` 对锚 `/tmp/my-k156f-full.s`。
