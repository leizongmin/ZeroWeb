# 刀79b 证据：AnimationEvent 构造器 WebIDL 绑定补全（2026-11-29 s10k91）

刀：part05.js 单文件（基于兄弟席刀79 `1b1987c62` 后的树；刀号撞号三查——兄弟席 00:42:52Z 先落刀79 dom idlharness 收集面，本刀按双席位协议取 **79b** 后缀消歧）。判据页 `css/css-animations/animationevent-interface.html` **19P/23F → 42P/0F**（+23P/−23F，电池 census 簇 23F 全清零）。

## 刀形

勘验定谳（solo 23F 四机制清壳）：AnimationEvent 走共享 `_defineEventSubclass` 工厂直赋（无 ES 绑定转换、无必参校验、own 槽 writable:true）。承 **TransitionEvent `_tevWrap` 专设包装先例**（不动共享工厂——波及面仅本类；ProgressEvent M4-S16 → TransitionEvent → 本刀同族第三例）：

1. **type 必填 TypeError**：`arguments.length < 1` 抛 TypeError（「Missing type argument」断言面；`new AnimationEvent(undefined)` 不受累——按参数个数区分缺失与 undefined，后者照转 `"undefined"`）。
2. **animationName DOMString 转换**：es-dictionary——undefined 成员＝缺省→`''`；显式值 `String()` 转换（null→`"null"`／false→`"false"`／0.5→`"0.5"`／[]→`""`／[1,2,3]→`"1,2,3"`／对象→`"[object Object]"`，valueOf 对象走 toString 臂不咨询 valueOf）。转换在 init dict 重写层完成，共享工厂 `!= null` 门只见转换后值——无需动工厂。
3. **elapsedTime double 转换**：复用 `_tevElapsedTime`（undefined→0；ToNumber；NaN/±Infinity→TypeError——css-animations-1 非有限值断言族 6 键）；函数签名加可选 `iface` 消息品牌参数（缺省 `'TransitionEvent'` 向后兼容零漂移）。
4. **只读印制**：构造后 `Object.defineProperty(ev, prop, {writable: false})` 重定义 own 槽（assert_readonly own-first descriptor walk 断言面；animationName/elapsedTime 两键，pseudoElement 语料无钉不动）。

spec 链接：css-animations-1 §interface-dom（https://drafts.csswg.org/css-animations-1/#interface-dom）。

## 验证链

**solo**：判据页 42P/0F rc=0。邻域 8 页 solo 逐页（多文件逐个调用纪律）：event-dispatch 31P/1F＝刀76 收编形恒等；event-order 1P/5F＝刀75 记载形；animationevent-pseudoelement/marker-pseudoelement 页级 T＝伪元素未实现域既有；其余三页待电池逐页对账。

**电池门**（B 臂刀78 树 transcript `k78-arm-battery.log` md5 锚 vs 本刀 transcript，逐页首跑 segment 分组差分）：

- 总账：**883P/415F/8T → 906P/390F/7T**（ΔP=+23 与刀面精确同值）。
- 首跑仅 4 页漂移，逐页归因：
  - `animationevent-interface`：**+23P/−23F（19/23→42/0）**＝刀面精确兑现；
  - `Element-getAnimations.tentative`：dP=0 dF=−2 dT=−1（17/7/1→17/5/0）＝已知非确定页抽签带（25 行复跑变体→22 行截断变体；刀78 轮 solo 三抽 18P 恒已立档）；
  - `event-order.tentative`：+1P/−1F（0/6→1/5）＝已知截断带向刀75/76 记载基线形回位；
  - `AnimationEffect-getComputedTiming.tentative`：−1P/+1F（40/3→39/4）＝翻转子测「localTime reflects playbackRate immediately」墙钟敏感族——**同二进制 solo 三抽 Pass/Pass/Fail 翻转＝抽签方差铁证**，非刀伤（本页零 AnimationEvent 构造面）。

**dom 腿名册恒等门**（`make testharness-dom`，guard 900s 窗，DOM-EXIT=2＝guard 时限收割非内容失败）：总账 58,348P/1,955F/6T——**共享页 F 名册 10 行逐行恒等**（events 5＋nodes 4〔Document-URL 1＋MutationObserver-document 2＋remove-and-adopt-thcrash 1〕＋traversal 1）、T 6 页集逐页恒等（incumbent-global ×2＋Range-mutations ×2＋abort-signal-any＋cross-origin-named-access）＝零刀伤。总量暴涨面＝**兄弟席刀79（`1b1987c62`，idlharness 接口面解锁）本轮 fetch 新拉 3 页**（dom/idlharness.any.js／.window.js?include=Node／?exclude=Node）携 ~1,945F 未实现接口一致性池＝语料资产面骑乘（本腿二进制＝混树：本刀 part05.js 包装＋刀79 testharness.rs 收集器；其新页面不入共享页名册对账域，归因兄弟席刀79 刀面开池，非本刀回归非本刀判读域）。

## census

css-animations 族面 +23 真回收（族面不入 dom 头数）→ **84,781 维持，距 DC-3 校准线 ≥94,093＝9,312**。
