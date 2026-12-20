# 刀89-B 前置证据轮：B 档 enumerable:true 风险评估（s10k100）

日期：2026-11-29 ｜ 性质：纯审计轮（零源码刀、零 build）｜ CONTINUE 指令：语料 for-in 依赖面定位＋风险评估清单先行

## 结论

**依赖证据不构成阻塞，刀89-B 可动**。电池 dom 语料 15 处 for-in 全谱无精确键集断言（幸存形态全覆盖）；shim 内部 208 处 for-in 零处迭代活 DOM 对象；Rust 常驻钉零破坏。真实刀体工作量集中在 **B 档 readonly 写点迁移**（v1 事故 378-ADDED 案卷为现成底账）＋ **instanceof 接线探针矩阵**（NamedNodeMap 实证不齐）。

## ① shim 内部消费域：208 处 for-in 全查

`grep -rEn "for ?\((var |let |const )?[A-Za-z_$]+ in " crates/engine/src/js_dom_shim/part*.js`＝208 处，迭代对象 tally ~135 个唯一表达式，**全部为内部 plain map/表/记录对象**（`_zw*`/`_r*`/`_k80*`/state 表/header maps/keyframe records/sanitizer face）。逐一核查的可疑名：

- part05:23148 `for (_sk in node)`——`node` 实为 postMessage 消息载荷（递归扫 OffscreenCanvas），plain；
- part05:11809 `for (k in proto)`——`_zwMakePath2d` 工厂字面量，plain；
- part06:25469 `for (tk in _elementTextTrack)`——id→TextTrack 注册表，plain；
- part03:17684/17707 `for (prop in src|keyframes)`——Web Animations keyframe 记录，plain；
- `window`（1 命中）＝part07:745 注释非代码；`atts`＝WebGL FBO 附件表，plain。

**零处迭代活 DOM 实例**（元素/节点/文档/事件/NodeList/HTMLCollection/NamedNodeMap）。原理佐证：Object.keys/assign/spread 只 own 不受原型 enumerable 影响，for-in 是唯一沿链枚举操作（刀89-A 已确立）——B 档开 e:true 对 shim 自身枚举**零直接泄漏**。

## ② 电池 dom 语料真实页面 for-in 依赖面：15 处全查

### 无过滤形（3 处，全部幸存形态）

| 页面 | 形态 | B 档注入后 |
|---|---|---|
| interface-objects.html:39 | `for (p in window)` **负断言**「无接口对象名入枚举」 | EventTarget e:true 后 window for-in 新增 addEventListener 等 6 键，均非接口名（构造器 own 非 enumerable）；Chrome 同形存活 |
| Body-FrameSet-Event-Handlers.html:89 | `getEnumerable(interface)` 对活元素/document/window 无过滤收集键集，`testEnumerate` **纯正断言**（assert_true 特定 on* 在集内） | 注入更多键不破坏正断言 |
| common.js:1068 getDomExceptionName | `for (prop in e)` DOMException＋`/^[A-Z_]+_ERR$/` 正检索 | DOMException 不在 B 档反名单（A 档已开，反受益）；零涉 |

### hasOwnProperty 过滤形（2 处，天然免疫）

- **Element-children.html:31**：`for (p in list)`＋hasOwnProperty 过滤→只收 own indexed；且 M3 起 HC 原型 length/item/namedItem 已 e:true 在产线（`51d8a6949`＋Rust 对齐 `b13988f2a`），本页零回归先例。
- **attributes.html:721** getEnumerableOwnProps1＋hasOwnProperty。

### plain map 形（10 处）

aliases/creators/expected/eventNames/unscopables/exposedNames/command maps——与 B 档无涉。editing 语料（对端 05 流域参考）同谱：commands/tests/attrs 全 plain；localStorage 遍历的 `length` e:true 是 Storage.prototype 自有面（part02:12398，非 B 档域，已在产线）。

## ③ Rust 常驻钉（enginelib）：零破坏

- **part13.rs:684** HC for-in 期望 `0,1,length,item,namedItem`＝M3 对齐形——HC 实际成员走 M3 专用挂载路径（e:true 已在产线），`_k89EnumFalse` 只管 _defOp/_defAcc 新挂载面，B 档门不触此钉。
- **part13.rs:1736 test_expando_enumeration_r3046**（R3046 钉实体）：断言用 **Object.keys**（own-only）＋`'foo' in el`（has 语义无涉 enumerable）——原型 enumerable 无关，零影响。
- **part07.rs:3988** Event.prototype 常量 enumerable:false 钉——B 档范围＝操作＋属性成员；常量不在 idlharness 断言域（part16-interface-proto:434「原型常量 enumerable 不被 idlharness 断言」在档），保持 e:false 不触。

## ④ 真实页面先例案卷

**scrollTop/scrollLeft 回滚（t6 qq.com，`8203b4781`）**：e:true 曾把 scroll 访问器混入元素 expando 枚举键 → 真实页面回归 → e:false 收口（gOPD 内省面不受 enumerable 影响，polyfill 正常装载）。这是 B 档 Element/Node 开放的核心保守钉。三笔后见事实框定其效力边界：

1. 该钉钉的是「枚举面契约」而非「接口成员不可 e:true」——M3（HC）与刀89-A（A 档 19 接口）已两次增量违反同契约，电池全程 ADDED=0；
2. WebIDL spec/Chrome 真实形态＝接口原型成员 [[Enumerable]]:true，元素 for-in 在 Chrome 本就含全链成员（scrollTop/scrollLeft 在 Chrome 可枚举）——B 档是向 Chrome 对齐方向移动；
3. 本仓真实页面回归捕获网＝site-optimizer 流（独立运行），06 目标裁判＝语料电池四腿。

## ⑤ 刀89-B 刀位设计（风险评估→执行输入）

**核心冲突**：B 档 e:true 解锁枚举断言后同 test 推进到下一断言层（assert_readonly＝`desc.set===undefined`＋wrong-object throw＋`.name`/`.length`），而 B 档 readonly 的 legacy 落 own 槽语义是 shim 内部承重墙——`set:undefined` 直上＝v1 事故重演。

**写点迁移底账（现成）**：v1 事故 378-ADDED 全集 `/tmp/k89-badd-dom.s`（v2 ADDED=0 空文件对照在档）＝B 档 readonly legacy 落槽写点的完整依赖清单：createDocument XML 元素 prefix/localName/namespaceURI（221 行）、`_zwMEl` classList own 挂载（132 行，R151/R152 先例页）、零散 25（contentType/detail 重置/cloneNode/lookupNamespaceURI/createAttribute）。迁移形先例＝刀89-A A 档九处（_zwMakeAttr 6 字段＋MutationRecord ×3，defineProperty own 直落）。

**三步刀面**：
1. e:true 开放（`_k89EnumFalse` 删 10 接口；**NamedNodeMap 保留**——instanceof:false 未修前不能加 receiver guard，见 3）；
2. B 档 readonly set:undefined＋写点全迁移 defineProperty own 直落（清单按 v1 378 案卷反推源码位）；
3. 升级形五件套覆盖重定义形随行（泛化臂 `name in proto`/`typeof ==='function'` 守卫跳过既有挂载，须就地重定义）——**instanceof 接线风险点**：Node/Element/Document/Event 实例 instanceof 预期齐备（proxy getPrototypeOf trap＋R3019 ctor 占位），CharacterData/NodeList/HTMLCollection/NamedNodeMap 需先探针矩阵核证，缺线接口退化为 guard-less 形（只收 enumerable＋name/length 层，wrong-object 层留档）。

**预期收益**：~406 行 REMOVED（Node 126/Element 105/Document 89/Event 46/CharacterData 24/EventTarget 6/NodeList 2/NNM 8）→ census ~87,210，距 DC-3 ≥94,093 预期 ~6,883。

**验证协议**（v1 教训在档）：solo 迭代 ADDED=0 守恒 → **电池四腿必射**（solo 对 B 档落槽语义零覆盖）→ Rust 常驻钉门（make test 域 part13/part07）→ census 实测收账。

## 工件

- shim for-in 全表：/tmp/forin-bodies.txt（208 处＋上下文）
- v1 写点底账：/tmp/k89-badd-dom.s（378 行）；v2 对照：/tmp/k89v2-badd-dom.s（空）
- 基线名册：/tmp/k88-batt-{dom,san,tt}.s
