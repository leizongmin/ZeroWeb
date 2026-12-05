# 刀203（s10k203）证据：R130 detached-doc body 视图创建时点 k176 登记——dom-tree-accessors-001 Illegal invocation 13F 全灭（净 +3P·余 10F 为真 UBE 断言面，另域）

日期：2026-12-05 ｜ 基线：k202 收编后 ｜ A 臂 bin `8d9ec8950536b217fcff4f0e71d07463`（k202 终版同源重建）／**B 臂 bin `027780cfe74c833820bc8c9362a591a6`**

## 目标页与签名

`shadow-dom/untriaged/shadow-trees/upper-boundary-encapsulation/dom-tree-accessors-001.html`：k202 收账时 1P/13F 挂账域，13F 全部经
`addClassNameToAllElements(document, root, className)`（＝`document.createNodeIterator(root, SHOW_ELEMENT)` 逐节点 `node.className = className`）抛
`TypeError: Illegal invocation`。

## 根因（probe5 ARM 二分＋probe6 逐节点 k176 态实证）

页 `populateTestContentToHostDocument` 对 `implementation.createHTMLDocument('')` 产物 docEl 起全元素 NodeIterator walk，BODY 视图命中即抛。
R130 detached-doc 面（part03:34361–35300）三视图登记态不齐：docEl（`_eK176de`）/headEl（`_eK176he`）**创建咽喉登记**、body 视图仅
**doc 级 `get body()` 懒登记**（`_eK176bdy`，part03:35250）。walk 直达 body 视图先于任何 `doc.body` 读，Element.prototype 路由 setter
（part16 `_defAcc`）的 k176 严格臂判未注册 → Illegal invocation＝13F 全灭根因。

证据链（zz-k203-probe5/6，修前 bin）：
- ARM1–4 修复触发点二分：仅 ARM2（walk 中 `n === doc.body` 身份读）令 BODY set 存活——懒登记触发点＝`get body()` 读，与根因严丝合缝；
- probe6 `__zwK176Has` 逐 walk 节点态：`BODY{k176Has:false}`、HTML/HEAD/TITLE/P 全 true。

k120 面（part05 `_k120Body` getter 4209）无懒登记臂——同形判据体不走该臂，实证被踏面为 R130；**k120 面同形缺口挂账不修**（无失败页证据，不为一次使用扩面）。

## 刀面（单文件 1 行）

part03.js body 视图构造点（35010–35015 HTMLBodyElement setPrototypeOf 块后）补创建时点登记（docEl/headEl 同款 trio 形）：

```js
try { if (globalThis.__zwK176Reg) globalThis.__zwK176Reg(body); } catch (_eK176bdy2) {}
```

幂等登记零行为漂移（WeakSet add 无副作用）；bin 特征串 `_eK176bdy2` grep=1。
spec：https://webidl.spec.whatwg.org/#dfn-create-operation-function （平台对象创建即登记语义）

## 修后复核（B 臂 bin solo）

- 目标页 **1P/13F → 4P/10F**：Illegal invocation 类全灭、3 测翻 P；余 10F 为真 UBE 断言面（shadow tree 内容仍可从 owner document
  的 title/images/embeds/plugins/links/forms/scripts/getElementsByTagName/anchors/all 访问）——HTMLCollection supported-property-names
  按 shadow-including root 过滤域，与本刀 walk 抛错域不同，挂账另刀。
- probe2（D 序确定性复现页）walk 全 ok；probe5 四臂全 ok（修复后无需触发点）；probe6 `BODY{k176Has:true}`＝创建时点登记在位。
- 探针页已停车 `/tmp/k203-probe-backup/`（6 页）并移出语料。

## 配对 A/B solo 判读（A＝stash part03 重建 k202 同源 bin，B＝刀面 bin）

wc 通道 25 页（k202 verify 18 页＋dom 语料 7 页）；A/B 计数恒等除目标页外**零漂移**：

| 页 | A | B |
|---|---|---|
| dom-tree-accessors-001 | 1P/13F | **4P/10F** |
| 其余 UBE/custom-elements/shadow-dom 17 页 | 全绿或挂账域恒等（test-007 1F/test-009 7F/test-011 1F/window-named-001 1F/attachShadow 2F） | 恒等 |
| dom/nodes Document-adoptNode 4P / importNode 5P / Node-cloneNode 135P / cloneNode-XMLDocument 1P / appendChild 11P / traversal NodeIterator 766P | 全绿 | 恒等 |
| dom/nodes/DOMImplementation-createHTMLDocument | 13P/0F | 13P/0F（首两轮误写 `dom/` 路径＝空集空证，修正路径第三轮补 A/B） |

第一轮误用 wc 通道跑 dom/* 页＝7 页空集（corpus 根错配），作废；第二轮 testharness-dom 重跑＋第三轮单页修正，两轮 A 臂重建均
`_eK176bdy2` grep=0 断言、恢复重建 md5 恒等复证。

## 电池（wc 腿 corpus-only，bin `027780cf`，21:41:02–21:49:11 = 8m09s）

发射断言过：bin md5＋特征串 `_eK176bdy2` grep＋探针停车检查（PROBE-NOT-PARKED 门）。EXIT=1（有 F 常态）。

**k202 电池 P=18245/F=452/T=10 → k203 P=18352/F=449/T=10**：F −3＝目标页 3 测翻面；T 恒等；F∪T 多重集 comm
**GONE=3 全为 dom-tree-accessors-001、NEWIN=0＝零 REG**。ΔP=+107 归因闭合（逐页 Pass 桶 diff）：
目标页 +3（刀增益）＋`shadow-dom/declarative/gethtml.html` +104（**已知截断抖动页 ±150-200 家族，F 集零差排除，
不入账**——dom-leg 判读基线先例）。census 刀键入账 **92,344＋3→92,347，距 DC-3 ≥94,093 剩 1,746**。

## REG

solo 配对 A/B（wc 通道 25 页＋dom 通道 7 页）＋电池 F/T 多重集 comm：目标页（改善）外零漂移。
