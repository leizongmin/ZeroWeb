# 刀85 收账：idlharness 接口对象结构面收编——30 接口 wrapper 二分（no-ctor throw/ctor 转发）＋NodeFilter arrow funify＋XPathResult 全链结构化＋@@unscopables 三接口＋ctor/base-proto 收尾 relink＝solo 三页 F 1540→1386（ADDED=0/REMOVED=154）（s10k95，2026-11-29）

刀体三文件：`crates/engine/src/js_dom_shim/part16-interface-proto.js`（刀85-A~F 六块，IIFE 内刀80-C 之后新增 ~280 行）＋`crates/engine/src/js_dom_shim/part06.js`（`_xpathMakeResult` 槽化）＋`crates/engine/src/js_dom_shim/part03.js`（R134 Element unscopables null-proto 化）。判读域二进制（release runner）：`4ca007cde835adfb53e2a871178bf22f`（solo6 终态）。

## 判据来源（idlharness.js 实证段，pin `31597693`）

- test_self（1458-1560）：接口对象 typeof 'function'／callback 接口对象 proto === Function.prototype（消息文本「is not Object.prototype」为 harness 陈旧文案）／class string／base-proto 链（interface_object.prototype 的 [[Prototype]] === 父接口原型对象）／IsConstructor（有 [Constructor] 才 true）／裸调用 throw TypeError／new throw TypeError（无 [Constructor]）。
- test_member_constant（2120-2160）：常量描述符 {writable:false, enumerable:true, configurable:false}。
- callback interface 对象（2142-2145）：**不得有 prototype 槽**。
- @@unscopables（1944-1990）：值须 null-proto 对象且键恰为 [Unscopable] 全表——**多余键败**。
- prototype.constructor：断言 === 接口对象自身；常量的 enumerable 不被测试。

## 刀面（六块，part16-interface-proto.js）

- **刀85-A** globalThis own 描述符（9 接口 MutationObserver/MutationRecord/XMLDocument/ShadowRoot/NamedNodeMap/CDATASection/AbstractRange/StaticRange/Range）：现状 enumerable:true 时重定义为 {value, writable:true, enumerable:false, configurable:true}。
- **刀85-B** prototype.constructor（10 接口 AbortSignal/CDATASection/CharacterData/Comment/CustomEvent/DOMImplementation/DocumentFragment/DocumentType/ProcessingInstruction/XMLDocument）：重定义；**无 own 时补挂**（8 接口 prototype 被 Object.create 替换过、constructor 仅在原型链），值取接口对象自身，{writable:true, enumerable:false, configurable:true}，已合规幂等跳过。
- **刀85-C** @@unscopables：Document 3 键（prepend/append/replaceChildren〔ParentNode〕）／DocumentFragment 3 键（**无 ChildNode**——mixin include 只有 ParentNode）／DocumentType 4 键（before/after/replaceWith/remove＋ParentNode 3）／CharacterData 4 键；`_k85Unscopables(keys)` 工厂 `Object.create(null)`，描述符 {writable:false, enumerable:false, configurable:true}。附带 part03 R134 Element unscopables 值改 null-proto 8 键（补 replaceChildren/slot）。
- **刀85-D** callback/常量容器：`_k85FunifyCallback('NodeFilter')` 用 **arrow 函数**（无 prototype 槽、无 [[Construct]]——V8 普通函数 prototype 槽 configurable:false 不可 delete，sloppy try 内静默 no-op，solo2 定谳）＋name defineProperty＋常量复制**保三属性**（写死 writable:true 会覆盖泛化臂规范形 {writable:false,...} 致 64 行「should not be writable」回潮，solo1 定谳）＋globalThis {writable:true, enumerable:false, configurable:true}。`_k85XPathResult()`：普通 function＋name 补 'XPathResult'（未命名函数表达式 name=''，solo5 定谳）＋proto=Object.create(Object.prototype)＋接口对象/原型常量双层挂载（接口对象层 {w:false,e:true,c:false}、原型层规范 {w:false,e:false,c:false}）＋constructor 非 enum＋`_zwXp` 槽路由成员（7 accessor enumerable:true＋iterateNext/snapshotItem）＋prototype 槽三 false 冻结＋globalThis 替换。
- **刀85-E** 30 接口 wrapper 二分（dom.idl constructor 伪成员表）：
  - `_k85NoCtor` 19 接口（AbortSignal/AbstractRange/Attr/CDATASection/CharacterData/DOMImplementation/DOMTokenList/DocumentType/Element/HTMLCollection/MutationRecord/NamedNodeMap/Node/NodeList/NodeIterator/ProcessingInstruction/ShadowRoot/TreeWalker/XMLDocument）——**无条件 throw wrapper**（裸调用与 new 均 TypeError，1546 行断言），prototype 槽保留供成员挂载、静态 own/symbols 复制、prototype 冻结、constructor 重指、globalThis 保描述符替换。
  - 11 ctor 接口（Event/CustomEvent/EventTarget/AbortController/Document/DocumentFragment/MutationObserver/Range/StaticRange/Text/Comment）——转发 wrapper：`this === undefined/null/globalThis || !(this instanceof w)` 则 throw（**EventTarget 特例**：shim Window face 布线使 globalThis 原型链含 EventTarget.prototype，sloppy 裸调用 `instanceof` 恒真，须显式排除 globalThis，solo3 定谳）；`_k85Len = {Event:1, CustomEvent:1, Text:0, Comment:0}`（Text/Comment data optional 不计必参、Event/CustomEvent 必参 1 个——其余取 orig.length，solo5 定谳）；name/length/静态 own（跳 name/length/prototype/arguments/caller）/symbols 复制＋prototype 槽三 false＋constructor 重指 w＋globalThis 替换。
- **刀85-F** `__zwIdlTable` 驱动全接口 ctor 链收尾 relink：`setPrototypeOf(globalThis[name], globalThis[父])`——wrapper 替换 globalThis.X 后泛化臂（part16-idl-proto）旧 relink 绑定 orig 引用全断，「prototype of Text is not CharacterData」30 行（solo3 显形定谳）。
- **part06** `_xpathMakeResult` 槽化：prototype 存在时构造空 res＋非枚举 `_zwXp` 槽 {type,snap,idx,snapLen,single,number,string,boolean}（预计算 node string 值）＋setPrototypeOf(XPathResult.prototype)；**回退分支保留旧 own 成员对象字面量**（prototype 缺席防护）。

## solo 六轮迭代（判读域逐步收敛，node --check → 构建 → 三页 → comm 对账）

| 轮 | F | 收敛动作 | 定谳教训 |
|---|---|---|---|
| base | 1540 | — | — |
| solo1 | 1540+40 新 | NodeFilter funify | 常量复制保三属性（覆盖泛化臂规范形＝64 行 writable 败） |
| solo2(b) | 1492 | arrow 函数＋ctor 补挂 | V8 prototype 槽不可 delete；8 接口 constructor 无 own |
| solo3(c) | 1450 | EventTarget globalThis 排除＋85-F relink | globalThis instanceof 特例；wrapper 替换次生面 |
| solo4(d) | 1434 | no-ctor throw 二分 | 「didn't throw as a constructor」≠ bare-call（grep 截断误读教训） |
| solo5(e) | 1398 | `_k85Len` 表＋XPathResult name | length 规范值表；未命名函数表达式 |
| solo6(f) | **1386** | DocumentFragment unscopables 键集 | ChildNode 不 include DocumentFragment |

## 终态判读（solo6，三页 any＋exclude/Node＋include/Node）

- **F 名册 comm：ADDED=0 / REMOVED=154**（F 1540→1386；P 1171→1283＝+112，ΔP<154 差额＝页预算截断落位非回归）。
- 分页：any 442→375（−67）／exclude 805→719（−86）／include 293→292（−1）。
- 构成（154 行按断言形态分组）：复合「existence and properties of interface object」72（bare-call throw＋new throw＋typeof＋class-string 组合，刀85-E/A/B）＋XPathResult 全链 29（刀85-D）＋prototype.constructor 22（刀85-B）＋must-inherit 19（callback Function.prototype＋base-proto 链，刀85-D/F）＋unscopables 12（刀85-C）。
- t84 回归守门（刀85 字节域 debug 15.87s 真实编译，test-guard 包装）：t_na **207.5ms**<700 ✓；overlay early=37.6/late=8.4/total **132.7ms**<1200 且 late≤6×early+80 ✓；5 passed 含 named_access_late_attribute_grant 语义测试——wrapper 在 Event dispatch 热路径（内部 `new globalThis.Event` 20 处）零 perf 回归。
- 首轮 t84 守门假跑记录：`cargo test -p zero-engine --lib t84_` 0 matched（4398 filtered out）＝t84 在 `tests/integration`（包 `zero-integration-tests` --test t84_overlay_cache_regression）非 engine lib——目标 crate 定位错记档。

## 回归风险与兜底

- no-ctor throw（19 接口）与 ctor 转发 throw 守卫：语料 `new Node()`/`new Element()` 类用法电池兜底（chain85 dom 腿判读）。
- globalThis 替换 30 接口＋NodeFilter/XPathResult：engine shim 内部对 `globalThis.Event` 等构造点走 wrapper 转发——t84 已验 dispatch 热路径。
- EventTarget instanceof 特例排除 globalThis：iframe/shadow doc 面不涉（window face 布线仅顶层 globalThis）。

## 残面（不闭，挂后续刀）

- obj-eval 族（Node 60/Attr 7/EventTarget 6 等）＝window.js idl_test setup「Illegal invocation」81 行簇——独立刀位。
- NodeIterator/TreeWalker 实例原型链 ~30 行（D 面）——独立刀86。
- enumerable 断言 598 行（R3046 钉）与 ~150 assert_inherits own-on-instance 族——留档。
- length/name 残余散行。

## 探针归因链（zz-k85-probe.html 三版，跑后已删）

- v2.0：EventTarget wrapper 形态证明生效（pctor===v/prototype 三 false/new-ok）→ 反转定位到 globalThis instanceof 恒真。
- v3.0：18 接口 bare-call 全验证 → 反转定位到「as a constructor」断言（1546 行）。

## 电池 chain85（09:23:57–09:40:37Z，判读 bin `13ec6d4da23a8ff5b474e475af59f89b`＝已推 3599015e4 域树净重建〔rebase a13c80cac→3599015e4 并入 html 流 2328a95b0，≠solo 域 4ca007cd＝先例同款两形〕；四腿 md5_pre==md5_post 恒等；CHAIN85-EXIT=0）

- san 773P/5F/0T：计数与基线恒等（5F＝既有挂账面）。
- dom **59,202P/1,396F/3T**：F 名册 comm **ADDED=0 / REMOVED=154**——REMOVED 集**与 solo 域逐字节恒等**（diff rc=0）＝电池域零额外回归（no-ctor throw＋ctor 转发守卫＋unscopables＋relink 全链零语料伤，`new Node()` 类用法电池兜底过）；T 名册逐页恒等（3 页集）；ΔP+95 逐页闭合＝any +67＋exclude +86＋include +1（＝154 翻面）− Range-mutations-replaceData −59（截断振荡带，刀83 −362/刀84 +267/+606 同族）＝**+95 精确闭合，零未知页**。
- tt 2,288P/14F/18T：计数与 F/T 名册恒等。
- ref：Layout 521/521＋Text 204/204＝725/725 恒等。
- rc=2 三腿＝既有 Fail 行 make Error 1 常态（memory：rc 只留痕计数为准）；san 腿 9 秒＝全缓存热常态。

census：**+154 → 86,397，距 DC-3 ≥94,093＝7,696**（ΔF=−154 全为真翻面；截断带 ±59 不入，刀79/81 惯例）。
