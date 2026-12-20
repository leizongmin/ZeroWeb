# 刀 k231：tentative behaviors API（HTMLSubmitButtonBehavior＋attachInternals({behaviors})＋EI.behaviors）

- 日期：2026-12-06
- 语料：`custom-elements/element-internals-behaviors.tentative.html`（15 子测）
- 目标红键 14：双锚（k230-s1/s2）恒等在列——校验 TypeError 七键＋冻结数组三键＋subclass 拒＋state preserved＋空数组缺省
- 结果：语料 solo **15/15 全绿**（14 红键翻绿＋1 既有绿零扰动）；钉面零漂移；电池双轮见文末

## 根因谱

判据页 PlatformProvidedBehaviors explainer（MicrosoftEdge tentative API）三面全缺：

1. **`new HTMLSubmitButtonBehavior()` ReferenceError**：shim 无此平台行为构造器。
   判据「HTMLSubmitButtonBehavior cannot be subclassed」先 `new` 成功再 `class
   Sub extends` 后 `new Sub()` 期望 TypeError——constructor 面与 subclass 拒面
   双缺。
2. **`attachInternals({behaviors})` options 静默丢弃**：part04 attachInternals
   get-trap 臂 `function () { ... }` 不收参，part03 `_zwAttachInternals117`
   签名只有 `(sel, handle)`——init 整域无入口。behaviors 校验（instanceof/
   duplicate/same-type/cross-element）全域不存在，非行为值
   （string/null/undefined/plain object/number/DOM element）静默接受。
3. **`ei.behaviors` 成员缺**：EI 对象（obj117）无 behaviors getter——
   缺省空数组、冻结、不可改、附着后保留五断言面全红。

## 修复面（3 编辑）

### Face A — part03 全局行为构造器＋附着 WeakSet（17242 前）

`_zwAttachInternals117` 定义前注入：`globalThis.HTMLSubmitButtonBehavior`
幂等守卫（`if (!globalThis.HTMLSubmitButtonBehavior)`）下定义，构造器体
`new.target !== globalThis.HTMLSubmitButtonBehavior` 即 TypeError（类定义
extends 本身合法——prototype 链可挂，仅 `new Sub()` 拒）。旁挂
`_zwBehaviorsAttached231` WeakSet 供跨元素附着门（try/catch 幂等）。

### Face B — part03 `_zwAttachInternals117` 校验序列（17294 already-attach 门后）

签名加第三参 `init`。缺省/空数组零校验（`_k231Behaviors` 初始
`Object.freeze([])`）——no-options 既有绿面零扰动。`init.behaviors` 非
null/undefined 时依序：

1. `Array.isArray` 否 → TypeError（not an array）
2. 逐项 instanceof `HTMLSubmitButtonBehavior` 否 → TypeError（DOM element/
   string/null/undefined/plain object/number 六判据键同消息同门）
3. 重复实例（同值恒等 `_seenInst231` 线性扫描）→ TypeError
4. 同类双实例（`Object.getPrototypeOf(v).constructor` 身份入 `_seenCtor231`）
   → TypeError
5. `_zwBehaviorsAttached231.has(v)` 已附着他元素 → TypeError

全过后 `_k231Behaviors = Object.freeze(_bl231.slice())` 快照＋WeakSet 登记。

### Face B2 — part03 obj117 behaviors getter（17388）

`Object.defineProperty(obj117, 'behaviors', { get: ..., enumerable, configurable })`
返回 Face B 冻结快照——State preserved 断言靠 obj117 持久（同一 EI 对象
disconnect/reconnect 后 getter 仍闭包同数组）。

### Face C — part04 attachInternals 臂 options 透传（2147）

`function () { ... }` → `function (init) { return _zwAttachInternals117(sel,
handle, init); }`——单行改动，校验面全在 part03 机器。

## 验证

### 拼接体与 bin

- 拼接体（34 part 按 js_dom_bridge.rs include 序）`node --check` rc=0
- 特征串 grep 断言：'HTMLSubmitButtonBehavior cannot be subclassed'×1、
  `_zwBehaviorsAttached231`×4 全嵌入
- bin 重建 make 形单形状（`cargo build --release --bin` 无 `-p`，电池 make
  通道同形）：md5 `f24fe25d0a82a8c9faa4df9aec8efa91`

### 语料 solo（test-guard 包装，bin f24fe25d）

- element-internals-behaviors.tentative.html：**SUMMARY Pass=15 Fail=0**

### 钉面零漂移（solo）

| 钉面 | solo 结果 | 定谳 |
|---|---|---|
| form-associated/ElementInternals-setFormValue | 55P/0F | k117d form 域净 |
| form-associated/form-disabled-callback | 10P/0F | 既有绿净 |
| form-associated/ElementInternals-reportValidity-delegatesFocus | 1P/0F | 既有绿净 |
| ElementInternals-accessibility | 50P/0F | aria 域净 |
| state/ElementInternals-states | 4P/0F | states getter 净 |
| custom-elements/ElementInternals-role | 0/0 | runner 不支持
  get_computed_role/get_computed_label（页头 Unsupported 声明）＝非电池键
  （k230-s2 锚 0 命中），非本刀域 |

## htmlconstructor 18 键簇：诊断与延期（挂账）

本刀候选盘点时对 `custom-elements/htmlconstructor/`（18 红，newtarget.html
为主）做了完整诊断，**裁定延期**：

- 探针（zz-k231-probe，判读后删净）DUMP 定谳 `sameHtmlProto=true`：shim
  单 realm polyfill 近似下，iframe win 的 `HTMLElement.prototype` 与主
  realm **同一对象**（part05 R181 转发表 `win.HTMLElement =
  globalThis.HTMLElement` 整表共享）。
- newtarget.html 断言 `getPrototypeOf(Reflect.construct(w.HTMLElement, [],
  new.target)) === window.HTMLElement.prototype` **且** `!== w.HTMLElement.prototype`
  ——共享 prototype 下两断言矛盾（equals 过、not_equals 恒红），18 键簇
  非局部缺陷而是 realm 拓扑缺面。
- 真修＝per-frame interface object 分离（每 win 独立接口对象＋独立
  prototype，iframe doc 元素落 iframe realm 链）＝结构级大刀，k219 已显式
  延期同域。
- 窄刀证伪：照刀37 `_zwCtorClone37` 式逐 win 克隆 HTMLElement——直接翻红
  node-realm-preserved-across-adoption（R181 起源页，5P 存量绿，其成立
  恰依赖「收养后 realm 保持」＝与 newtarget 需求相反的身份语义）。spec
  真回归不做。

延期不移出池：结构刀立项需先解决单 realm polyfill 与 per-frame 接口的
共存面（iframe 接口表转发改为克隆表＋原型链重挂），挂账于 master.md。

## 电池双轮判读

launcher（/tmp/k231-battery-launch.sh，flock 单例＋逐轮 md5 内嵌断言
f24fe25d＋zz-k231-glob=0 门）；锚 k230-s1/s2（251/255 键，behaviors 14 键
双锚恒等在列）。

### s1 判读（15:46:13Z 起跑，~9.5min）

- 计数：**P=17,944 F=246 T=9，ft 键 255**（make RC=2＝含失败面常态）
- 对 k230-s1 键（251）comm：表面 GONE=15/NEWIN=19，闭合 251−15+19=255 精确
- GONE 15＝14 刀键＋1 Timeout 键（dialog 页整页超时未复现）
- NEWIN 19＝15 submit-behavior 家族红＋4 declarative-shadow-dom-opt-in
  存量红（k230-s1 截断假 GONE 的同四键回位；本轮该页跑满 115＝110P+5F，
  截断噪声带已筛）
- declarative-shadow-dom-opt-in 键位 wobble 与 k230-s1 判读同源（s1 预算
  位浮动），k230-s2 对锚无此搅动

### s2 判读与严格双轮闭合（对 k230-s2 键 255）

- 计数：**P=17,611 F=246 T=9，ft 键 255**（launcher EXIT=0）
- comm：**GONE=15 / NEWIN=15**，闭合 255−15+15=255 精确
- GONE 15＝恰 14 刀键＋1 dialog Timeout 键；NEWIN 15＝2 dialog Fail＋13
  submit-behavior Fail（见刀邻效应）
- **s1↔s2 ft diff=0 全等**；GONE 交集 15/15、NEWIN 交集 15/15
- knife tally：14 键 × 2 轮＝28 行双 GONE 集恒等，零 bonus
- Timeout 集变化恰一处：dialog 页 Timeout 双轮消失——页流真实走完形
  （本轮报 1P/2F），非刀键、非假 GONE

### 刀邻效应：submit-behavior 家族遮蔽红暴露（记档，不入刀账）

k230 双锚中两页均整页 Timeout 且 **0 子测可见**。k231 双轮两页均推进：

- `ElementInternals-submit-behavior-dialog.tentative.html`：Timeout 消失，
  页跑完（1P/2F）
- `ElementInternals-submit-behavior.tentative.html`：9P＋13F＋**Timeout 行
  并存**＝跑完子测后尾部挂起（dialog/submit 事件流 await 面）

机制归因：Face A ctor 存在前，页面 setup `new HTMLSubmitButtonBehavior()`
ReferenceError 杀整段脚本体（双页 0 子测可见）；ctor 存在后 setup 推进、
子测落盘。15 暴露红＝行为实例属性层（`.form`/`.labels` 只读、`:default`
选择器、formNoValidate 绕过校验、dialog 集成、precedence 规则）＝**锚内
缺席形非绿形**（k230 期即红、被 Timeout 遮蔽），非本刀造成、零既有绿翻红。
此为 k232+ 刀域：行为实例属性面＋提交集成。

P 浮动 s1 +614/s2 −45＝遮蔽暴露＋页预算截断噪声已知带（k230 双轮 −622/+326
同族），不入账。

### census

GONE 14 刀键＝14 子测翻绿，按键数记账：**92,550 + 14 → 92,564，距 DC-3
校准线 ≥94,093＝1,529**。（submit-behavior 家族 +10 可见 Pass 为遮蔽暴露，
待 census 协议独立跑核对，不入本刀账。）
