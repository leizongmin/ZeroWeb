# s10k114 · 刀101'：核心 DOM 接口 @@toStringTag

**日期** 2026-11-30\
**刀位** dom idlharness 簇 Stringification 24 行（assert_class_string `[object Object]`）\
**刀体提交** `879cc989f`（push 时 pull --rebase 并入上游 css 流刀k183 `1a023b345` sizing composition——.rs 域零 shim js 相交但 bin 变：rebase 前本地号 `90ff855bf`、patch-id `a5b1eb740e599e42d5734b12c7ea408220d632ef` 重放保真。HEAD 复验重建 bin `1058f615be8a601a75bd42ea2b771142`：idlharness solo filter 2547P/122F 恒等＋Text-splitText 6P/0F＝刀100/101' 判读域零扰动自动闭合）\
**判读二进制** BIN_MD5 `c69e3a41d5409817c2a0083fb921edeb`（k101p v1，rebase 前码域）\
**基线锚** 刀100 定锚形（solo 2529P/140F / dom 60,067P/150F）

## 背景与修形

F 集聚类：dom 余 150F 中 140F 集中 idlharness 三页（exclude=Node 101＋any 28＋include=Node
11，两变体 ×2 重复≈70 独特键）。最大同族根因簇＝Stringification 24 行——`assert_class_string`
全族 `expected "[object X]" but got "[object Object]"`：shim 核心接口缺
`Symbol.toStringTag`（WebIDL §3.6.9.1 interface prototype object 的 own 标记）。

修＝part16-interface-proto.js 尾部集中块（拼接序末 part，全部接口装配完成后）：19 接口
prototype defineProperty toStringTag（value+configurable:true——writable/enumerable 缺省
false 恰合 WebIDL {w:false,e:false}；Attr/PluginArray/R5000 Event 族同款先例）。幂等守卫
（已有 own 正值跳过）；try-catch 全包（接口未装配域静默跳过）；trap 层拦截域
（HTMLCollection/NodeList 部分视图）own 读优先不受扰。

## 判读（五腿，BIN_MD5 `c69e3a41`）

| 腿 | k100 基线 | k101p | 判定 |
|---|---|---|---|
| solo idlharness | 2529P/140F | 2547P/122F | **R=18/A=0**（ΔP+18＝ΔF−18 算术精确闭合） |
| dom 电池 | 60,067P/150F | 60,000P/132F | **R=18/A=0**（全 Stringification 键移除） |
| TT | 2289P/15F | 2289P/15F | 恒等 |
| SAN | 773P/5F | 773P/5F | 恒等 |
| reftest | exit 0 | exit 0（Layout 521/521＋Text 204/204） | 恒等 |

单页定向预判读：`idlharness.window` 两页 112F→98F（R=14/A=0）＋`idlharness.any` 28F→24F
（R=4/A=0）。探针页判读后已删。

## k100diag 探针二轮定谳链（剩余 6 键非本刀域）

1. 第一轮（原型链逐接口）：Text/Comment/df/NodeList 工厂产物 getPrototypeOf === 对应
   interface prototype 且 toStringTag 可读——**原型链正常非断裂**；PI（XMLDocument 路径）
   原型＝EventTarget（真断裂）；HTMLCollection tag 可读但原型非 HTMLCollection.prototype。
2. 第二轮（实例级 own 读）：**Text/Comment/df 实例 `t[Symbol.toStringTag]`＝'HTMLDivElement'**
   （toString.call＝'[object HTMLDivElement]'）——探针页与 idlharness 页环境行为分裂；
   idlharness 页 `String(document.body.children)`＝'string'（原始串）＋`idl_test setup`
   Illegal invocation——**idl harness 页特定环境的独立簇**（setup 域污染嫌疑），与
   toStringTag 缺失不同根因。

## 残挂账（下一刀输入）

**dom idlharness 余 132F**（solo 122F 同源）三亚簇＋环境分裂：

dom idlharness 余 98+24F（≈122 独特键）三亚簇：
①`idl_test setup` Illegal invocation（×2）——域级污染嫌疑主线索；
②prototype getter 无 brand check（AbortSignal aborted/reason、Node isConnected 等约 10 键
——「getting property on prototype object must throw TypeError」）；
③`Element/CharacterData operation remove()` writable iff not unforgeable（defineProperty
writable:false 致 expected true got false）；④工厂产物 Stringification 6 键（上节环境分裂
病面）；⑤PI 原型 EventTarget 断裂；⑥customElementRegistry 全族 3 键。

上游 TT 1 行跨流协调仍挂。
