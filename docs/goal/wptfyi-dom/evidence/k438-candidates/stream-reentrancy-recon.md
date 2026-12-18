# k438 recon stub——stream reentrancy 13F（k437 落库后续，单页单簇）

日期：2026-12-18 14:3x · 作者席：5582fc1f 续实例（k437 作者席）· 性质：只读 recon
（k437 电池窗内：树冻结、未构建、未 solo、未触 tracked 文件；本文件为新增未跟踪
evidence，不在冻结域）。

## 残 F 构成（k433b-r3 B'' dp fset 权威 96F 内的 13 行，单页）

`domparsing/stream-html-reentrancy.html`，接收者＝普通元素原型面
`target.stream{HTMLUnsafe,AppendHTMLUnsafe,PrependHTMLUnsafe}`（part04:16147 prop
门 + part15:72 名单——非 documentElement facade）。fail message 实证（r3 b 腿 log）：

| 族 | 断言失败形 | F | 机制 |
|----|-----------|---|------|
| B | `assert_false: the script whose end tag was being processed does not run expected false got true` | 3 | script end tag 处理点缺 **microtask checkpoint**——MO 微任务里的 abort 到位前 #late inline script 已跑 |
| C-M5 | `assert_not_equals: customized built-in template constructor ran at microtask checkpoint got disallowed value null` | 3 | customized built-in `<template is=… shadowrootmode=open>`：shadow root attach 后无微任务检查点升级，ctor 从未跑（abortPromise=null） |
| C-M4 | 同上 | 3 | `<template is=… for="m">`：DPU patch（marker Old→New）后无检查点升级，ctor 未跑；patchedTextAtUpgrade 断言连带 |
| A-M2 | `assert_equals: foster-parented formatting element connectedCallback ran expected 2 but got 0` | 3 | `<template for>` 内容 `<b><a is=…>1</b><table>` 表格文本 foster-parenting 窗内 customized built-in 完全未构造（connections=0）；连带 PI marker 保留断言 |
| A-M1 | `promise_test: Unhandled rejection Error: timed out` | 1 | documentElement.streamHTMLUnsafe（**iframe** 内，part05 `_k406MakeStream` facade 面）：foster-parented CE reaction abort 后某 promise 不决＋body 属性合并语义 |

## 实现锚点（现行 HEAD 5626be640 域，k435b+k437 字节后）

- **prepare 点**：part15-positional.js:2060-2110 分类链（src/type/async 读＋
  k435b 五臂路由）——B 族检查点属位＝script end tag 之后、此分类之前。
  spec：https://html.spec.whatwg.org/multipage/parsing.html#scriptEndTagT1Body
  （script end tag → perform a microtask checkpoint → prepare the script element）。
- **MO 投递机制**：part01.js:14807 `_moScheduleFlush`（shim 侧 `queueMicrotask`）
  ＋ `_moFlushObserversNow`:14827——V8 微任务队列在宿主 execute 边界逐跳排水
  （script-sandbox/v8_runtime.rs:1568 既有语义）。shim 无自排水桥。
- **缺桥实锤**：webview.rs 56 个 `__zw` 桥中无 perform-microtask-checkpoint 面
  （grep 零命中）——B 族修复需新宿主桥（`try_catch.perform_microtask_checkpoint()`
  曝出），流链 script 端标处调用。爆炸半径限定流链。
- **DPU 面**：part15c-dpu.js:697 `__zwDpuApplyScoped`（template-for patch 本体）＋
  part15:2737 `dpuTplFor` 探测＋part15:2989 流链 apply 调用点——C 族升级属位＝
  apply 之后、同检查点窗。
- **DSR 流面**：part15:2226 嵌套 DSR 形 template 整装豁免（消费面在宿主 sr
  字段/SR op 下发，close 终轮补发位）；top-level 形 plain template 物化。C-M5
  升级入队点＝SR op 下发处（attach 完成）＋DPU apply 处（patch 完成），两处
  共用同一 checkpoint 队列。
- **CE upgrade**：part03.js:18195 `_zwCeUpgradeByNameInRoot`（既有按名走查升级）；
  流物化面 inert 桥（part05:12064 `fragmentAddedUnsafeInert`）＋runScripts:true 时
  自主 CE 同步构造已工作（同页绿案 reaction_log=["connected"] 实证），缺口限定
  customized built-in × foster-parenting/DPU 上下文。
- **documentElement facade**：part05.js:3890 `_k406MakeStream`（k406 全缓冲臂）——
  M1 与原型面不同管道，单列。

## 修法草案（待 solo 定谳收窄）

1. **B 族**：宿主桥曝 `perform_microtask_checkpoint`；part15 分类链前调用。
   风险：k435b drain 时序（deferQueue close 序）扰动须 solo 对表。
2. **C 族**：DPU apply 后（及 shadowrootmode attach 后）将 pending customized
   built-in template 升级经 `queueMicrotask` 入队（patch→ctor 序保持）；
   与 B 族检查点共用时点。k433b 解章臂交互先对表。
3. **A-M2**：**已定谳机制（第二轮侦察，part15c-dpu.js:445 `_dpuNativeNode`）**：
   原生重建用裸 `dn.createElement(tag)`＋事后属性拷贝——`is` 属性 setAttribute
   在创建之后，重建产物永不咨询 customized registry（无 ctor 无 connected），
   connections=0 全族解释。修形＝拷贝环前先抽源 `is` 属性，`createElement(tag,
   {is})` 创建（create 期 upgrade，入活树时 connectedCallback 触发＝原 a＋重建
   a 两次连接＝expected 2）。自主 CE 已绿的差异面＝createElement 对自主名本就
   走注册咨询，仅 `{is}` 选项缺口。tmp 脱体 div 的表文本 foster 重构产物同为
   重建源，`{is}` 修复同盖。SVG/MathML 外来内容既有 FIXME 挂账不扩面。
4. **A-M1**：documentElement facade 面独立小刀（abort 后 body attr 不合并＋
   closed 不决定位）；与 k406 挂账 X8 邻域，收尾并账。首个 timeout 点待探针
   二分（slowRan 不决或 abortPromise 不决）。

## 探针计划（电池窗后）

zz 探针页四臂（探针 Pass 消息嵌测试名——wpt-probe-pass-messages-dropped 纪律）：
① B 检查点时序（MO abort vs #late 执行先后）；② C ctor 时序（patch/attach 完成前
后＋队列序）；③ A-M2 foster 上下文二分（±table、autonomous vs customized）；
④ M1 docEl body-attr。solo 先行（单页 ×3 抽样）再进批，电池门 NEW-F=0 同基双臂。

## 协作与边界

- k437 电池窗纪律已遵守：本 stub 只读＋新增未跟踪 evidence；树/构建/solo 未触。
- X1+X3（核验席 93c4b688 认领）、X2（续席 r1493367 认领）域零重叠。
- 刀号 k438 撞号三查已清（/tmp、master.md、commit 零占用，2026-12-18 14:3x）。
