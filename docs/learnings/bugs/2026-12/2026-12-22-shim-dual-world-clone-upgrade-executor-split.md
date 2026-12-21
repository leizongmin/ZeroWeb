---
date: 2026-12-22
modules: engine
---

# js_dom_shim 双世界克隆/升级执行体分裂——刀面必须先探执行路径归属

## 问题描述

刀 k503（face 7：`custom-elements/upgrading/Node-cloneNode-customized-builtins.html`
inconsistent-is 克隆脸）初版刀面只落 part03 工厂域：`_zwDeepCloneEl` 克隆核加内部
is 值传播＋`_ceUpgradeElIfRegistered` 升级原语解析序翻转。刀后 solo 门目标页字节
恒等（350B 0P/1F，NEWF=0 GONEF=0）——刀面零效果。

## 根因分析

同一「元素克隆＋自定义元素升级」语义在 js_dom_shim 里有**两个世界两套执行体**：

1. **工厂世界**（plain 对象域）：`_zwDeepCloneEl`/`_zwMEl` 处理 plain 元素。
2. **trap 世界**（handle 代理域）：引擎物化的 handle 元素 cloneNode 真身在
   part04 trap 克隆块（物化新 handle→再走升级原语），工厂域克隆核完全不触达。

探针插桩（克隆核计数器）实证：源是 handle 代理时 E1（工厂克隆核）零触发，
全部走 E2（trap 克隆）。trap 克隆尾又缺 is 值传播——克隆新 handle 在
`_zwCeIsValByHandle` 表无印记，升级解析回落到 is **属性**现值（my-div2），
而 spec（DOM §concept-node-clone 元素分支＋HTML §look-up-a-custom-element-definition）
要求按源的内部 is 值（createElement options 创建时定格；setAttribute('is',…)
只改内容属性不回写）解析。

第二层：升级解析有**四个执行体**（`_ceUpgradeElIfRegistered` 升级原语、
`_ceUpgradeNode`、`_ceEntryFor` 连接走查消费臂、define 走查收集臂），全部
属性优先；场景 2（未定义 is→attr 变异→define→append 双升级）由连接臂消费，
仅修原语不够。第三层非缺陷：part05 getPrototypeOf trap 的引擎属性臂产生
「instanceof 已是新类」的**幻影**——属性逐字复制＝spec，真升级由
setPrototypeOf 落 `_zwUserProto` 后覆盖。

## 解决方案

- part04 trap 克隆尾：读源 own 槽/handle 表 is 值→落克隆新 handle 表键
  （k493 importNode 克隆臂 part06 同形先例）。
- part03 四臂解析序统一：槽 → handle 表 → 属性回落（含 spec 链接注释）。
- 验证链：探针 12 轮定谳→KNIFE-SOLO-PASS→电池 JUDGE-PASS（NEWF=0、
  GONEF=1 恰 face 7、pages/lines parity 530/22037 恒等）。

## 方法论（可复用）

- **刀面前先探执行路径归属**：同名语义可能有双执行体，插桩计数器
  （E1/E2 分域 DIAGS）一跑即知，不要默认刀面落在「源码里看起来像」的那份。
- **assert_true 首败抛出会截断后续诊断**：探针合并单 test 诊断串或故意置
  false 让全序跑完。
- **instanceof 不证明真升级**：proto trap 幻影可让 instanceof 提前为真；
  ctor 执行日志（构造器内 push 标记）才是真升级判据。
- **`new Error().stack` 栈诊断抓真凶调用链**：多臂疑云时在目标点插栈捕获，
  一次定位实际执行臂（如 `_ceRunCtor ← _ceApplyConn ← …`）。
- 探针注意：registry 跨测试持久（同类名二次 define 抛「already been used」，
  合并单 test 或拆类名）；顶层裸抛无 `allow_uncaught_exception` 会整页
  Timeout（0 tests），探针页结构须对齐真页。
