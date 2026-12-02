# s10k80 刀67：Window EventTarget 方法面＝window-extends-event-target 2F 清翻（三自有槽恒等指 EventTarget.prototype＋多态接收者路由）

- 日期：2026-11-28（UTC 03:35 chain80 发射）
- 基线：chain79（刀66 后 dom 失败行净 33＝Fail 23＋Timeout 10；bin `b9197b40ff33`）
- 刀体：两文件（part05 `_zwEtRoute`＋三方法路由头；part06 命名化＋三槽指派），bin `f50137dab7a4`（发射锚断言＋链尾 md5 恒等）

## 判定（chain80，03:35:48-03:54:07Z 四腿 18m19s，链尾 md5 `f50137dab7a4`==EXPECT_BIN 恒等）

- **san 773P/5F** 恒等（rc=2 既有常态）。
- **dom 失败行 33 → 31＝Fail 23→21＋Timeout 10 恒**：multiset comm **ADDED 0**、REMOVED 恰 2＝window-extends-event-target 两行（「EventTarget methods on Window instances…」「window.addEventListener respects custom this」）。
- dom P 总 57,858 → 57,774（−84＝页预算截断浮动带，F 构成恒等排除）。
- **tt 2290P/14F/18T**：F/T 集恒等＋Pass 多重集 md5 逐字节恒等（`3f6d0b180a89…`）。
- **ref 725/725**（Layout 521/521＋Text 204/204）恒等，0 Error。
- **census：+2 → 84,734，距 DC-3 校准线 ≥94,093＝9,359**。
- OR 残账刀后＝散池 21F＋T 10＝31。
- 兄弟 clone ZeroWeb-2 在飞 reftest-upstream（异 clone 异面）仅拉长腿墙钟，判定不受扰。

## 结构定谳（判据体＋接线面考古）

- window-extends-event-target.html 三案：
  1. **恒等案**（挂）：`window.addEventListener === EventTarget.prototype.addEventListener`（removeEventListener/dispatchEvent 同）——Window 方法面继承自原型，非自有副本。
  2. **custom-this 案**（挂）：`window.addEventListener.call(document.body, kCustom, fn)` 后 `document.body.dispatchEvent` 期望 listener 以 this=body 触发——注册须落 body 槽位。
  3. **nullish-this 案**（原已过）：`.call(null, …)` 期望落 window（jsdom 语义）——旧行为经 bubble 上行触发，路由后保持。
- 旧接线：`globalThis.addEventListener = _globalAddEventListener`（part03 tgt='win' 槽位机）＋document 自有方法（'doc' 槽位）＋`EventTarget.prototype.*`（part05，`_et_listeners` 泛型体）——三套独立函数对象。
- **零重赋值面**：全库 `EventTarget.prototype.*` 三方法唯一赋值点（part05:20714 区）＋globalThis 三槽唯一赋值点（part06:11595 区）；220 语料页用 window.addEventListener 全经路由②臂（行为保真）；语料零「window.addEventListener !== ET.prototype」反向断言。

## 刀面（两文件）

1. **part05 `_zwEtRoute(kind, thisArg, args)`** 多态接收者路由，四臂：
   - ① `thisArg == null` → globalThis（nullish 落 window，jsdom 语义）；
   - ② `this === globalThis` → `_globalAddEventListener`/`_globalRemoveEventListener`/`globalThis._zwWinDispatchEvent`（window 槽位路径全保）；
   - ③ `this[kind]` 为函数且 ≠ `EventTarget.prototype[kind]`（element proxy get trap 方法/document 自有方法/XHR 前缀原型等）→ 委派自有方法；
   - ④ 其余（`this[kind]` 恰为本原型方法＝裸 `new EventTarget()`/XHR/AudioNode 链尾接收者）→ sentinel 落 `_et_listeners` 泛型本体逐字保真。
   - 三 prototype 方法各加路由头（`_r67 !== _zwEtGenericFall` 判定），泛型体一字未改。
2. **part06**：window 派发本体（`function(event, drainOpts)`，`__zwDispatchImpl='part06-r5000'` 戳＋R139 named iframe 物化＋load 后 drain 链全保）命名化挂 `globalThis._zwWinDispatchEvent`；`globalThis.addEventListener/removeEventListener/dispatchEvent` 三自有槽改指 `EventTarget.prototype.*` 同一函数对象。

## 验证（solo＋电池）

- 29-part 拼接 `node --check` OK（10,528,550 B）。
- post-fix solo：window-extends-event-target **3P/0F rc=0**（pre 2F）；Event-dispatch-bubbles-true **5P/0F**（恒等）；EventListenerOptions-capture 1F＝chain79 既有行（散池既有簇，非本刀回归）。
- 编辑事故一次（part06 函数打开点错位吞原赋值行→concat `Unexpected token ')'`）当轮修正，未进发射域。

## 挂账

- 散池残余（按簇）：events 跨 realm 簇 6F（Event-dispatch-throwing-multiple-globals 2＋Event-timestamp-cross-realm-getter＋event-global-is-still-set 两页——incumbent/error-event 结构面）、nodes 簇 7F（Document-URL redirect＋Document-getElementById tree order＋MO-document 2＋attributes 2＋remove-and-adopt-thcrash）、window-named-properties 2F（Dynamic/Ghost——iframe contentWindow named access 重面）、traversal/keypress 散点。
- T 10 页结构性（webkit-animation 族 5＝CSS 动画时钟缺席、incumbent-global 2、abort-signal-any-crash、Range-mutations 2＝已知截断噪声带、cross-origin-named-access）。
- 渲染集成挂账继承（刀65）：绘制层高亮几何＋跨节点 Range 逐字形几何 FIXME。
