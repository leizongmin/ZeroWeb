# 刀 k232：submit-behavior 家族 15 暴露红——行为实例属性面＋:default 提交钮臂＋点击提交激活（barring 模型）

- 日期：2026-12-07
- 语料：`custom-elements/form-associated/ElementInternals-submit-behavior.tentative.html`（28 子测）＋ `ElementInternals-submit-behavior-dialog.tentative.html`（3 子测）
- 背景：k231 刀邻效应暴露的 15 submit-behavior 家族红（k230 双锚内整页 Timeout 0 子测可见＝锚内缺席形非绿形）；本刀收 14，1 键域外（rule 9 工作面不重叠）
- 目标红键 14：Face I 行为实例属性 6＋Face II :default 提交钮 4＋Face III 点击提交激活含 dialog 4

## 根因谱

PlatformProvidedBehaviors explainer（MicrosoftEdge tentative API）三面缺：

1. **Face I——行为实例 `.form`/`.labels` 无**：k231 Face A 构造器只有实例缺省
   字段（disabled/formAction/…），form/labels 只读 accessor 缺席；且行为实例
   与附着元素无反查通道（k231 `_zwBehaviorsAttached231` WeakSet 只出不进）。
   判据「.form returns the associated form / null when not in form」「.labels
   returns associated labels / read-only」全红。
2. **Face II——`:default` 不匹配行为提交钮**：matcher 仅有 k210 MENUITEM 臂
   （defaultchecked）。spec `:default` 语义＝form owner 内树序首个提交能力
   控件；custom element（FACE＋EI.behaviors 非空＋formAssociated）不在提交
   能力候选内，四判据键红。
3. **Face III——点击行为提交钮不提交**：proxy click 激活臂仅 INPUT/BUTTON
   （`_zwButtonEffType`）原生面；FACE＋behaviors 元素点击无提交动作。dialog
   集成（form method=dialog／behavior formMethod=dialog override／behavior
   value 传递 `_zwDialogClose`）同缺。barring 模型（behavior.disabled／
   disabled 属性／fieldset 传染 s215 首 legend 豁免／non-form-associated 不
   围）全域无。

## 修复面（part03 2 编辑＋part04 5 编辑）

### Face I — part03 构造器实例缺省＋原型只读 accessor＋owner WeakMap（17250 区）

- ctor 体补实例缺省（disabled=false、formAction/formMethod/formEnctype/
  formTarget/name/value=''、formNoValidate=false）——「has expected properties」
  in 面＋「correct default values」缺省面。
- 原型 accessor：`.form` get＝`_zwBehaviorOwner232.get(this)` 反查附着元素
  proxy → `_zwCeIsFace117` 门 → `_zwCeFormOwner117(owner)`（EI form 域单源：
  form 内容属性 k221 在档门＋祖先走查双臂）；`.labels` 同形 →
  `_zwInternalsLabelsPlain117`。get 在身无 set＝只读 descriptor 面。
- `globalThis._zwBehaviorOwner232 = new WeakMap()`（try 幂等）——行为实例→
  proxy 反查表。
- 附着校验全过后逐实例 `_zwBehaviorOwner232.set(behavior, proxy117)` 登记
  （校验抛错不留半挂 owner）。

### Face II — part04 `:default` 臂重构（7444 区）

k210 MENUITEM 臂嵌为 `:default` 首分支（defaultchecked 语义逐字节保）；
新增提交钮臂：

- 自身提交能力候选：BUTTON（eff submit|''）／INPUT（submit|image）经
  `_zwButtonEffType`；custom tag 含 '-' → `_ceInternalsAttached.get(proxy)`
  EI.behaviors 非空且 `_zwCeResolveEntry117(proxy).formAssociated`。
- form owner：proxy.parentNode 祖先走查（32 步）。
- 命中判定＝`form.querySelectorAll('*')` 树序走查首个提交能力控件即本元素
  （identity 比较）；disabled 不失格（native disabled submit 按钮仍匹配
  spec 语义，钉面「Disabled custom element still matches :default」）。
- 无 owner／非候选落宿主链既有语义。

### Face III — part04 点击激活臂＋提交链 behavior 通道（8512 区＋16505 区）

- 激活臂（INPUT/BUTTON 原生提交块后）：custom tag 门 → proxy → EI.behaviors
  非空 → `formAssociated` 门 → barring 三门（behavior.disabled === true／
  disabled 属性 `__zw_has_attr*`／`_zwFeDisabled` s215 传染含首 legend 豁免）
  → form owner 取 `_zwCeFormOwner117(proxy)` FACE 单源 → 有 owner 直调
  `_zwRunFormSubmit(_elKey(fs,fh), fs, fh, proxy)`。
- 提交链 behavior 通道：`_zwBehaviorSubmitterProp232(submitter, name)` 帮手
  （FACE＋EI.behaviors 非空 → behaviors[0][name]；否则 null）——
  `formNoValidate === true` 绕过 `_doValidate`；method 缺省时
  `formMethod` 回落；dialog 分支 value 缺省时 behavior `value` 回落。

### 误提交回归修正（判读内迭代）

首轮 solo：13 同步红翻绿但 2 barring 绿键翻红（outside-form／disconnected
不提交面）。探针（zz-k232-probe，判读后删净）DUMP 定谳
`form=undefined | parentChain=DIV>BODY>HTML | fired=1`——proxy 树通道正确
无 owner 而提交仍发＝`_zwSubmitBtnDefaultAction` 的 sel 反链
（`__zw_parent(frmSel)` 位置路径通道先行）在元素移出 form 后 sel 仍指旧位
（form 内）→ 陈旧路径命中 FORM 误提交。修＝激活臂不走
`_zwSubmitBtnDefaultAction`，改 `_zwCeFormOwner117`（proxy 树通道，摘除/离
树门正确）＋`_zwRunFormSubmit` 直调（调用形状与 16427/16444 逐参恒等）。
原生 INPUT/BUTTON 面不经此臂（custom tag 门隔离），原生钉面零涉及。

## 验证

### 拼接体与 bin

- 拼接体（34 part 按 js_dom_bridge.rs include 序，
  `grep -o 'include_str!("js_dom_shim/[^"]*\.js")'` 全序）`node --check` rc=0；
  刀体特征串嵌入断言 `_zwBehaviorOwner232`×11、
  `_zwCeFormOwner117(_k232cPx)`×1、`_zwBehaviorSubmitterProp232`×4
- 判读 bin（make 通道形状）md5 `a2408d21d2d250b177887f8906508865`

### 源码注释订正撞窗与两账闭合（doc-comment 先例形，双 md5 记档）

激活臂头注释初稿描述旧机制（`_zwSubmitBtnDefaultAction` 自吸收），发射后
（round-1 在飞窗内 16:23:06Z）订正为 FACE 单源描述。bin 时序：

- `a2408d21`（16:20:59Z 建，注释前源）＝round-1 判读域
- round-2 起 16:33Z：launcher md5 断言先于 make（盘上仍 a2408d21 → 过），
  随后 make 按 mtime（注释订正 16:23 > bin 16:20）重链出
  `613fe9ac`（注释后源）＝round-2 实际判读域
- 双轮 md5 差＝纯注释字节差（判据体/刀体零差，特征串计数双侧恒等）；若
  s1↔s2 ft 键恒等即电池规模直接证明注释行为中性，同时构成严格双轮判读对；
  提交源＝注释后源（重建即 round-2 域，无第二账）

### 语料 solo（test-guard 包装，bin a2408d21）

- ElementInternals-submit-behavior.tentative.html：**24P/3F＋页 Timeout 行
  并存**（3F＝Styling via :default〔渲染流 selector 域＝兄弟流工作面，rule 9
  记档不碰〕＋implicit-submission 两键〔send_keys 断言红非挂〕）；两 barring
  回归键翻回绿（outside/disconnected）
- ElementInternals-submit-behavior-dialog.tentative.html：**3P/0F**
- element-internals-behaviors.tentative.html：**15P/0F**（k231 面零扰动）

### 钉面零漂移（solo，Fail=0 不变量全守）

| 钉面 | solo 结果 |
|---|---|
| form-associated/ElementInternals-setFormValue | 57P/0F |
| form-associated/form-disabled-callback | 10P/0F |
| form-associated/ElementInternals-reportValidity-delegatesFocus | 1P/0F |
| ElementInternals-accessibility | 53P/0F |
| state/ElementInternals-states | 4P/0F |

（setFormValue 55→57、accessibility 50→53 的 P 漂移＝页流推进暴露形，
Fail=0 不变量守。）

### 原生回归钉（html-semantics 语料）

- the-button-element/button-click-submits.html：**12P/0F**（原生提交激活净）
- the-button-element/button-click-submits-with-commandfor.html：**6P/0F**
  （s211 command/commandfor 净）
- k210 menuitem `:default` 钉页：本 clone 语料无 `defaultchecked` 判据页
  （grep 零命中）＝无可用钉；k210 臂字节逐字节保＋:default 四键绿＋电池
  全语料兜底。

## 电池双轮判读（launcher `/tmp/k232-battery-launch.sh`，flock＋逐轮 md5 断言＋zz-k232-glob=0 门；锚 k231-s1/s2 255 键）

### s1（bin `a2408d21`，16:22:48Z→16:33:11Z，兄弟席 cargo test CPU 争抢窗）

- 计数：**P=16,681 F=230 T=9，ft 键 239**（对锚 GONE=18 家族 14＋opt-in 4；
  FT 较锚少 16＝页预算截断形——submit-behavior 页 Timeout 挂起吃墙钟下游
  页预算位移＋兄弟席争抢放大）
- 家族 GONE 恰 14 刀键（Styling 驻红＋页 Timeout 键驻＝非 GONE 双确认）

### s2（bin `613fe9ac`，16:33Z→16:44:12Z，空闲机）

- 计数：**P=16,767 F=230 T=9，ft 键 239**（launcher EXIT=0；make 按 mtime
  重链注释后源，md5 断言在 make 前用盘上 a2408d21 通过——判读域见两账闭合节）
- 对 k231-s2 键（255）comm：**GONE=18 / NEWIN=2**，闭合 255−18+2=239 精确
- **s1↔s2 ft diff=0 全等**＝双 bin（纯注释字节差）电池规模行为中性直接证明，
  同时构成严格双轮判读对；Timeout 集双轮 9=9 与锚恒等（comm 0 行）
- **GONE 18 分解**：14 刀键（Face I 6＋Face II 4＋Face III 4 含 dialog 2）零
  bonus；另 4＝declarative-shadow-dom-opt-in（页 s2 只跑 90/115 子测＝89P+1F
  +页 Timeout，4 红键截断位外缺席形——k227 期 stash 仲裁在案的存量红基座位
  移 wobble，s1↔s2 恒等排除刀因）
- **NEWIN 2 分解**：implicit-submission 两键（participates/dispatches click）
  ＝**锚内缺席形暴露非新回归**——k231-s2 页 9P+13F 挂起前未打印此二键，本
  轮页流推进（提交动作真实发生后 promise_tests 走更深）后落盘为 Fail＝真红
  现形；记档刀邻效应不入刀账（implicit submission 机器＝挂账刀候选域）
- knife tally：14 键 × 2 轮＝28 行双 GONE 集恒等
- P 浮动 −844＝截断噪声带（opt-in 页 −21P＋页预算位移族）＋刀邻暴露；k230
  −622/k231 s1 +614 同族已知带

### 判读工具 traps 复确认

`grep -c '^Timeout '` 对 s2 log 静默零输出（wptlog-grep 二进制失效假绿先例
再现）——awk 定谳 T=9；ft 提取一律 `LC_ALL=C awk`＋`sort`。

## census

GONE 14 刀键＝14 子测翻绿，按键数记账：**92,564 + 14 → 92,578，距 DC-3
校准线 ≥94,093＝1,515**。（NEWIN 2 为缺席形暴露非新红，零 census 影响。）
