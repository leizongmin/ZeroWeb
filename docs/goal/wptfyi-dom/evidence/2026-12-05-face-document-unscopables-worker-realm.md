# 面解剖（无刀）· dom/idlharness.any.js Document @@unscopables＝worker realm 域定谳（2026-12-05）

面行（k187 起 dom 锚常驻 1F，k189 换基复验 dom 3F 构成之一）：

```
Fail dom/idlharness.any.js :: Document interface: existence and properties of interface prototype object's @@unscopables property
```

## 判据体（resources/idlharness.js）

接口有 `[Unscopable]` 成员 → 原型须 own 挂 `@@unscopables`：data descriptor（无 get/set）、不可写、不可枚举、可配置、值对象 null 原型、零符号键，且 `Object.getOwnPropertyNames(值对象)` **逐一须在声名集内——多余键即 "unexpected property" 红**；无成员 → 原型不得有 `@@unscopables`（else 分支 assert descriptor undefined）。

## 声名集来源（语料 interfaces/dom.idl）

`[CEReactions, Unscopable]` 标记仅三处：ParentNode mixin 三操作（L124-126 `prepend`/`append`/`replaceChildren`）、ChildNode mixin 四操作（L145-148 `before`/`after`/`replaceWith`/`remove`）、Element.slot（L371）。`Document includes ParentNode`（L133）。html.idl 零 Unscopable 标记（grep 空）。

## 两页装载集分歧（F 行根因）

| 页 | idl 装载 | Document 声名集 | shim 四键挂载结果 |
|---|---|---|---|
| `dom/idlharness.any.js`（`META: global=worker`） | `idl_test(['dom'],['html'])`——**fullscreen.idl 不装** | {prepend, append, replaceChildren} 3 键 | 多出 `'fullscreen'` → extra-key 红＝**F 行根因** |
| `dom/idlharness.window.js?exclude=Node` | `idl_test(['dom','fullscreen'],['html'])` | 上述 3 键＋`fullscreen`（fullscreen.idl `partial interface Document { [LegacyLenientSetter, Unscopable] readonly attribute boolean fullscreen; }`） | 四键恰合 → 该行 Pass（k189rv dom log 在案） |

shim 现状挂载＝part16-interface-proto.js:1556-1557（刀105' `0e8d3072b` 落的四键合并，`_k85Unscopables(['prepend','append','replaceChildren','fullscreen'])`），值对象 null 原型/writable:false/enumerable:false/configurable:true 本身合判据，唯键集暴露互斥。

## 两页互斥证明（单一静态对象不可两全）

`do_member_unscopable_asserts` 全部调用点两处：L2314（`test_member_operation` 体内）＋**L2189（`test_member_attribute` 体内，函数区间 2164-2257）**。window 页 `Document interface: attribute fullscreen` 行（rv log Pass 在案）内嵌 unscopable 断言——键必须 own、writable/enumerable/configurable、value:true——**移除 `'fullscreen'` 键＝该行立即红**。any 页禁键（gOPN extra-key）↔ window 页要键（gOPD 存在性），静态 shim 对象无法同时满足。

Proxy/trap 按页分流方案否定：trap 需要页判别信号，唯一可见判别物＝window 页 setup 产物 `self.xmlDoc`（idl_test 装载回调赋值，先于测试执行）。shim 读测试页 setup 产物分流＝teaching-to-the-test 耦合，违「shim 只实现规范行为」原则，不取。

## 真浏览器两页为何全绿

any 页 `META: global=worker` 在真实 WPT 只跑 worker 全局；harness 全局型判定走 exposure_set（L665 `if ('Window' in self)` 等 `in self` 探测，**非** `[Exposed]` 解析——L2290/L3036 显式 `TODO: Consider [Exposed]`）；worker 无 Document → 该接口整组测试不执行。本 runner 无 worker/嵌套 realm 分型，所有页一律 window 型 realm → Document 在案被测 → 四键静态面暴露互斥。

## 结论

**面＝worker realm 基建族**：修复＝runner realm 分型（`META: global=worker` 页不暴露 Window-only 接口），与 djcr 2F、window-named-properties true faces 共同收敛的 iframe/worker 嵌套 realm 待决主题。shim 单面不可修，本面不做 shim 侧手术；realm 基建落地时随分型自然消（或按「should not exist」断言面翻绿）。

时点注记：解剖时点树上有 k192 席在飞字节（testharness.rs 定时器队列洞写者探针分流＋part05/part06 `_zwSafePush` 扫＝k190 crash 家族收口方向，与 realm 域无涉）；本解剖纯静态读面＋k189rv dom 日志取证，零字节手术，不扰在飞批。
