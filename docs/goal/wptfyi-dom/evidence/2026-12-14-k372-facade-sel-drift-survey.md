# k372 前置勘形：facade 换绑 → isConnected 假阴的根因栈（静态调查）

日期：2026-12-14。继承 k371 挂账首项「facade 换绑根因（引擎重注册面深项）」。
本文为纯静态勘形（零运行证据），k371 探针 b–j 结论为行为锚（kick 面 conn:false
＋复查面 conn:true＋handleEq:true＋same:false＋MO 账零移除）。

## 探针事实回放（k371）

- 流物化 script 元素 facade（gate 捕获的 `orig`）在 kick 面读 `isConnected===false`，
  同刻 `doc.querySelectorAll('script')` 扫出**同 `__zwHandle`** 活体（part03 k371
  复验臂即据此兜底）。
- `same:false`＝querySelectorAll 返回的是**另一 JS 对象**——注意这**不**证明
  registry 换绑：本 shim 的 querySelector 族按次新建 facade（WeakMap 键只在创建
  原实例上，part03.js:22754 在册注释），`same:false` 与「同一节点」兼容。

## isConnected getter 三条通道（part04.js 4254–4340）

sel 形 facade（parsed/querySelector 产物，携带缓存 selector）：

1. `__zw_contains('html', sel)` 宿主查含（4305–4311）——**sel 漂移即 miss**；
2. k260 pendResel 重插窗补偿（4321–4330）——只覆盖「重插已声明、宿主未反映」
   窗，流 settle 漂移无 pendResel 记录 → 不救；
3. miss 且无补偿 → **`return false`（4331）——sel 分支无任何 handle 兜底**。

handle 形 facade（createElement 系）有 R5247 前置短路（4278–4298）：宿主持久
`__zw_selector_for_handle` 反查＋querySelector 同 handle 核验＋contains——**仅
`!sel && handle` 分支持有**。

## 三腿同断模型（kick 面恒 false 的充分栈）

流物化 script facade 在 settle 后三条判活腿可同时断：

- 腿 A（若 sel 形）：缓存 sel 漂移——settle 期兄弟插入/容器重物化使位置型
  selector 失配；miss 落 4331 恒 false。
- 腿 B（若 handle 形）：R5247 短路要求宿主 handle→selector 反查命中**同
  handle**——若流 settle 换代重注册同样刷新了宿主 selector 映射条目，旧
  selector querySelector miss（或命中别 handle）→ 短路失败；
  继而 R90 `_zwNodeParent` 反链已被换代清（4267–4269 在册：apply 换代重注册
  清反链 → 上行断）→ 链断；
- 腿 C：R91 rect 探测兜底对 **script 元素恒空**（无布局盒，4264 在册已知盲区
  「text/comment 无 rect → append 后仍 false」同族）→ false。

三腿断 ⇒ 恒 false，与探针「持续 conn:false」吻合（非瞬态窗）。

## k372 仲裁探针设计（单页 30s solo）

kick 面 dump 五值即可定谳主断腿：
`orig.sel`（有无 sel＋值）、`__zw_contains('html', orig.sel)`、
`__zw_selector_for_handle(orig.__zwHandle)`＋querySelector 同 handle 核验、
`_zwNodeParent[handle]` 在册性、rect 非空性。
预期：恰一腿活/两腿断即主因归该腿；sel miss＋selector_for_handle 活 ⇒ 腿 A
主因（sel 漂移）；两 selector 同 stale ⇒ 腿 B（宿主映射被 settle 刷新＝真
「换绑」点，引擎侧深项）。

## 修复方向（按仲裁结果二选一）

- 腿 A 主因：part04 sel 分支 miss 后加 R5247 同款 handle 反查兜底（语义安全：
  真值锚是「文档实际含同 handle 元素」；显式 remove 由 R4200 前置 false 挡；
  静默移树则反查 querySelector 同样 miss → 不误 true）。一处小改，solo+电池
  走标准刀流程。
- 腿 B 主因：引擎 settle 路径刷新 facade sel/宿主 selector 映射的点定位
  （js_dom_bridge/quickjs_dom_bindings 重注册面）——深项，先定位再议修法；
  part03 k371 复验臂继续兜底执行面。

## 记账

- 本勘形由 k371 核验席（verifier-seat lineage）在 k371 收口后完成，k371 落库
  `11cdbb24e`（已推 origin/main）。
- part03.js:22754「registry 实例可被后续 facade 替换」在册注释与腿 B 呼应。
