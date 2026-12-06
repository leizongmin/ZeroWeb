# 刀k220 判读证据：form-associated 簇一期（ElementInternals validation 5 键＋R52 own 槽断链）

日期：2026-12-06（s10k220）　bin：r1 `7b00eab00994fc4873af4a2f2d87b1e8`（宽保留）→ 终判 r2 `2308e2101c6faaf36f7c0136127b68ff`（dash-tag 门收窄）
基线锚：k219-s4 = 17929P/280F/12T（F∪T 292 键，规范化键形 `page :: name`）

## 刀面

- part03（ElementInternals form 域修订，`_zwInstallInternalsFormDomain117` 共享安装器，trap/plain 双世界单点）：
  1. **setValidity 修订**：keys 加 `customError`（flags 直读，与 message 脱钩——判据
     "customError should be true" 钉面）；flags 全空强制 `message=''`（spec：无 flag 置位
     时 validation message 置空串——clear 断言 validationMessage==='' 钉面）；anchor 非
     shadow-including 后代抛 `NotFoundError`（旧 TypeError）；anchor 走查加 shadow 分支
     （parentNode 到 DocumentFragment nodeType 11 接 `.host` 续走——shadowChild/
     nestedShadowChild 合法钉面）。
  2. **validity getter 缓存**：`_ceValidityStateCache`（WeakMap，16388）宿主元素→缓存
     ValidityState 对象，getter 恒等返回（判据 `const validity = control.i.validity` 取一次
     引用跨 11 次 setValidity 读——旧实现每读新建对象断言恒旧值）。
  3. **willValidate 三 barred 门**：disabled 属性→false（旧有）；readonly 属性→false；
     祖先走查（≤64 跳）DATALIST→false、disabled FIELDSET→false（`!!anc.disabled` 活读，
     FIELDSET children 首个 LEGEND 直子豁免 `if (walk !== leg) return false`）——旧实现仅
     disabled 属性单门。
  4. **invalid 事件 cancelable:true**：checkValidity/reportValidity 两处
     `{ bubbles: false, cancelable: true }`（判据 assert_true(e.cancelable)）。
- part05（R52 消零清理条件收窄，20397 区）：**own 槽断链根因修复**——`delete
  _expando['@'+handle]` 把页面 own 槽（CE 页 `control.internals_`/`marker_`/组件状态）
  随消零一并湮灭 → remove/append 序列后 own 读全断。终形＝**dash-tag 门**：
  `_rv.tagName` 含 `-`（custom element）且桶含页面键（非 `::` 命名空间且非 `_zw` 前缀）
  时整桶保留，内建 tag 桶照删（R52 口径不变——首版「任意页面键保留」在 r1 电池被判读
  否决，见下）。

## 核心发现：R52 own 槽断链（五探针链定谳）

removeChild 触发 part05 R52 消零清理 → `delete _expando['@h']` 删整个 bucket → 页面在
元素上设置的 own 数据槽全灭。行为学特征（zz-k220-p2~p5，已删）：own 槽读断（ownKeys 空、
`control.i` undefined）但 IDL 面正常、CE 原型正常；fresh set 后立即可读写一致；re-append
复活原槽；重 attachInternals 被 once-only 章挡死（NotSupportedError）。R52 主凶（proxy
强引用泄漏）已 R4005 WeakRef 化，bucket 级强保留泄漏有界（页面弃持后滞留小对象）。

## 电池判读（launcher 单例 flock＋bin md5 内嵌断言＋TIME_LIMIT=1800 双轮）

**r1（宽保留 bin 7b00eab0）**：s1 17804P/277F/10T ≡ s2 17760P/277F/10T（F∪T 287 键
comm 空）。对锚：validation 5 键 GONE 干净；target-element＋property-reflection 两页
整页 Timeout→真子测行 flip（披露形非回归）；**ΔP −125 分解**＝gethtml +423（截断
wobble 族）＋ref-target·tentative 三页 −553（−210/−174/−169，确定性双轮恒等）＋validation
+5。−553 触发收窄迭代：首版页面键保留对内建 tag 页（ref-target 属性反射重度 expando
写入）桶级滞留疑致页预算吞吐跌——dash-tag 门收窄（终 bin 2308e210）。fae 语料 solo
恒等复核（85P/21F，F 集恒等）＝收编无损。

**r2（终判 bin 2308e210）**：s3 16560P/273F/10T ≡ s4 16680P/273F/10T（F∪T 283 键 comm
空＝字节恒等）。对 k219-s4 锚 GONE=11/NEWIN=2 全归因：

- **GONE 刀面 5**：willValidate／willValidate after upgrade／validity.customError／
  checkValidity()／reportValidity()（validation 页 9F→4F）。
- **GONE 摆动族 4**：declarative-shadow-dom-opt-in（DOMParser/document.write/iframe×2，
  k214/k215/k216 在册 110P↔86P 截断摆动族）。
- **GONE flip 伙伴 2**：target-element＋property-reflection 页路径名假行（k219 整页
  Timeout 形）。
- **NEWIN flip 披露 2**：target-element 真子测（GC 时敏在册红）＋property-reflection
  `.labels` 真子测（labels 反射面既有缺口）——两页 k219 整页 Timeout 时从未运行，
  k220 完成页披露既有红，非本刀新败。
- **ΔP −1369 精确闭合**：+5（刀）−812（gethtml wobble）−9（opt-in wobble）−210−174−169
  （idl-setters／imperative-setup／property-reflection）＝−1369 ✓。

## 跨流漂移定谳：ref-target −553＝k208 合并效果（非本刀 REG）

三页 ΔP 与 r1/r2 bin 无关（字节级同值）、跨 solo/电池语境恒定（solo idl-setters
2700＝电池 2700，2700 恰整＝测数帽形状非时间截断）→ 生成器静默减测。探针
zz-k220-d1（已删）：`'interestForElement' in form` = **false**（commandForElement/
popoverTargetElement = true、button 三者皆 true）→ helper 守卫
`if (!(reflected_property in createElement(type))) return` 静默跳过。
210 差值分解＝interestForElement 仅 button referencing 型仍注册（225−15=210 精确）。

根面＝part03:42852 DC-2 切片 2 `in` 预置名单：`_inNames` 通用 11 名单＋interestForElement
经 k208 条件化（仅 A/AREA/BUTTON——html 流 6dda81c26 11:56:24 +0800，input-invalid
「interestForElement should not be available on input」钉面；同刀 part04 getter/setter
臂同步收窄）。**k219 电池 bin 建于 k208 并入前**（k219 push 期 rebase 12 笔在电池之后），
k219 判读域不含 k208；k220 两 bin 均含 → −553 恒等。记忆条款 battery-leg-red-crossstream-
rebase-drift 实例。

**跨流冲突挂账**：input-invalid pin（html/ 域，05 流）钉 `in` 收窄 vs ref-target tentative
helper（shadow-dom 域，本流）期望宽 `in`（真 Chrome interestfor 全元素面）。重放宽 `in`
须同轴放宽 getter 臂，否则 helper 注册后 ~200 新败（净 −F 角度 k208 权衡成立）；若
Chrome 现行行为确为全元素，正解＝getter 臂按 spec 接口面重展＋input-invalid 判据体
重核（该页 pin 可能是旧 Chrome 行为）。归 05 流协调，本流不动其面。

## solo 终态（bin 2308e210）

- form-associated 族：85P/21F（fae2 宽 bin 与 fae3 收窄 bin 语料页 P/F 恒等，F 集
  diff 空）＝validation 9→4（残 4 键：validity and setValidity 残点／anchor TypeError
  门／owner form／:valid :invalid）＋form-associated-callback 4F＋form-disabled 8F＋
  labels 2F＋delegatesFocus 2F＋target-element 1F＋submit-behavior 2T（在册挂账）。

## k221 候选归因图（本轮只读定谳，未落刀）

1. **anchor TypeError 先行门**（validation 1 键）：判据 209 行非 HTML 命名空间 anchor
   expect TypeError，现实现无条件走查抛 NotFoundError——`createElementNS('some-random-
   namespace','foo')` 是 control 子元素走查命中不抛＝"did not throw"。修＝namespaceURI
   门先行（非 XHTML → TypeError，再走查 → NotFoundError）。
2. **升级形 internals host 身份分裂嫌疑**（validation setValidity 残点 1 键＋callback
   `.form` null 1 键）：p1 探针（new 直构）setValidity→validity 读回全绿；判据用
   `createElement('my-control')` 升级形首 setValidity 后 assert_true 断（失败无描述
   前缀＝121 行后裸 assert_true 形）；callback 页 wbd1 `internals_.form` 返 null 而同页
   `form.elements[1]===wbd1` 通过（_formControls CE 臂正常）＝升级形 hostOf/climb 断链。
   探针钉面：升级形 setValidity 写→validity 读＋`el.i.form === form1`。
3. **label FACE 臂**（labels 2F＋delegatesFocus 链 2F 起点）：trap 世界
   `_zwIsLabelableSelTag`（24774）仅七内建 tag，`_zwLabeledControl` 两调用点
   （24824/24864）加 `_zwCeIsFace117(cand)`（plain 版 16589 已有 FACE 臂）→ label.control
   ＋R4004 label 点击转发＋R4003b label.focus 前递三面同修。
4. **formDisabledCallback 状态机**（form-disabled 8F）：`:disabled`/`:enabled` FACE 臂
   （part04:7591 `_rdAble` 七内建＋FACE 判定；有效 disabled＝own attr∨disabled-fieldset
   祖先同 `_zwFeDisabled` 传染口径）；派发机＝升级尾初派（disabled 在场 [true]）＋attr
   变更/fieldset.disabled 变更/插拔 sweep 有效态变化派发（祖先已 disabled 时 own attr
   翻转不派＝判据钉面）；FormData/submit 排除 disabled FACE＋包含 enabled FACE
   （setFormValue 值消费 `_ceFormStateVals`）。
5. **owner form／:valid :invalid**（validation 2 键）：R57 收集面 CE 臂（form.checkValidity
   消费 FACE customError）＋part04:7295 伪类 `_validityState` CE 臂。
6. **target-element GC**（1 键）：时敏族在册，低优先。

## 收尾留痕

fmt rc=0 零 .rs 变更（纯 .js 刀面）；探针页电池前删净不入库（p1~p5 电池前＋d1 判读后）；
判读键形统一 `page :: name`（首版 comm 提取式 292/287 全量假对换＝形状失配，双侧同提取式
重建后闭合——comm-baseline-extraction-shape-mismatch 教训复训一次在案；锚 canon 文件名
碰撞覆盖一次（/tmp/k220-s4.canon.txt 被 r2-s4 提取覆盖）→ 换名重建闭合并留本注记）。
