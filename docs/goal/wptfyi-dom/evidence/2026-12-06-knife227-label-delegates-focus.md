# 刀k227：label delegatesFocus 双臂——focus() 委派＋label mousedown 焦点转发＋host 补派级联

刀面终 bin `bf6d8fc914de4bbbefbba2afd12d5d78`（eef627232 基线上 part04.js＋part06.js；
特征串 python 字节计数：bin 内 `_k227sr` 15＋`_fzLbl` 13＋`__k227fwd` 0＝trail 剥离净）。
k227 候选首项（label-delegatesFocus 2F）收口：**2F→0F**，census 92,536→**92,538**，距
DC-3 校准线 ≥94,093＝1,555。

## 根因链（probe 十测切分＋trail dbg 定谳）

目标页双测基线红：两测均断言 input focus 事件＋`document.activeElement === host`＋
`shadowRoot.activeElement === input`，焦点全程不落。probe zz-k227-a 十测切分（4 CE 类：
FACE+df:true／FACE+df:false／plain host+df:true／df:false host；t7/t8 走 test_driver.click
真实指针链；判读后删除）。

**第一段（API focus() 不委派）**：t1 host.focus() 无 input focus 事件——part04 proxy
focus() 全序（R148）无 delegatesFocus 分支，焦点恒落 host 本体。修复＝focusable area gate
之后插委派臂（Arm 1）：`proxy.shadowRoot.delegatesFocus === true` 门＋复用
`_zwDialogFocusDelegateR4600` focus delegate 分辨器（autofocus 锚优先＋树序首可聚焦后代
＋嵌套 delegatesFocus host 递归）→ delegate 自身 focus() 走既有焦点全序
（shadowRoot.activeElement 锚＋document.activeElement host retarget 同源）。
df:false／无 shadow／无 delegate 落空维持本体聚焦（既有序不变）。t1-t6 全绿（委派链、
df:false 隔离、普通 host 委派、shadow 内 input 自 focus retarget）。

**第二段（label 指针点击不聚焦控件）**：t7/t8 click label 无焦点迁移——part06 `_zwFocusSel`
mousedown 默认动作（k109' Face A 祖先上溯）对 label 命中面：label 非可聚焦、祖先链无
可聚焦面 → 走查 miss 直接 return。修复＝miss 分支插 label 臂（Arm 2）：命中元素沿
parentElement 走查最近 LABEL 祖先（命中面即 label 的直命中形与 label 内 span 的祖先形
同径）→ `_zwLabeledControl`（for 属性→getElementById→k221 FACE 臂／无 for 子树走查）
→ ctl.focus()（FACE host 经 Arm 1 委派落 shadow 后代）。可聚焦交互后代命中面已被上方
祖先走查先手（a[href]/input 等）；不可聚焦交互面（meter/output）随 label 转发与 Chromium
同形。t8 绿（含 t6 聚焦史的跨 host 焦点转移形——目标页 test1→test2 同序）。

**第三段 dbg（t7 残红定谳，trail 插桩判读后剥离）**：t7 在「t6 聚焦 input1 后 blur 再点
同 label」形下仍无 focus 事件。`__k227fwd` trail 两层定谳：

1. **UA 指针 click 的 label 站不进冒泡链**：`_dispatchWithBubble` bubble 循环站序
   S:FORM/S:BODY/S:HTML——target=label 本体在 'all' 相位派发、label 不成 bubble 站 →
   R4004 激活转发（`_zwLabelActivationForward`）对「target=label 本体」的 UA 指针 click
   零入口（R4008 的 tgtIsLabel4008 豁免逻辑无到达路径）；dispatchEvent 落 label 本体
   同形跳站（t10 trail 同证）。spec activation behaviour 应转发 click 到控件
   （Chromium 同形）＝残面①（无语料钉面——label 家族 102P 全绿、目标页只断言焦点
   三元组）。
2. **host.blur() 不级联清 shadow 内焦点**：t6 留焦 input1 后 `document.activeElement.blur()`
   （返回 host）——`_zwMElBlur`（part03 plain 世界 blur 臂）只清
   `_zwMElFocused === node` 本体形，shadow 内 input 焦点态原样（preAE/postAE=MY-EL-A、
   preSRAE/postSRAE=INPUT 全程不变）→ 后续委托 focus() 命中 spec「已聚焦不重派」no-op
   ＝残面②（目标页无 blur 形）。探针 t7 复位改直接 blur input1 本体（其自身 blur 臂
   清 `_zwMElFocused`）后全绿。**残面②在 v4-v6 修复闭合**（见下章）。

## v1 电池回归发现与 v4-v6 修复（disabled-delegatesFocus）

**v1 电池 NEWIN=6**（bin `30999649`，双轮 s1/s2 同形）：语料页
`custom-elements/form-associated/disabled-delegatesFocus.html`（2026-10-30 入库，k226
电池 Pass——焦点直落 host 本体时三断言全真）翻红：Arm 1 v1 委派后**过早 return 跳过
host 侧标准序列**——focus@host listener、focusin@form、host.blur()→focusout@form 三面
全失（真回归、刀域内）。同轮其余 NEWIN＝基座位移面（见「电池」章）。

**v4 修复（补派＋级联）**：Arm 1 委派后 host 视角 retarget 补派——spec 聚焦 delegate 的
focus 事件 composed，外域观察者（host listener／form focusin）经 shadow 站 retarget 可
见；shim 尚无 composed 穿越派发（retargeting-focus-events 语料缺口面），host 本位补派
focus/focusin 等价可观察面，焦点态锚仍落 delegate（FIXME(composed retarget) 注记在案：
composed 站派发落地后移除）。补派哨＝委派前 `sr.activeElement` 为 null（shadow 内已有
焦点锚时本 focus() 是重复委派 no-op，不重派 host 侧）。blur 臂插级联：host.blur() 时
shadow 内有焦点锚 → 视同 host 本体失焦（清内层焦点态＋blur/focusout@host）。
v4 solo：disabled 页前二断言绿、focusout 仍红（级联判据 `_k227srB.activeElement` 恒
null，臂不触发）。

**trail 二次定谳（fragment 中继断链）**：diag 探针（zz-k227-diag）trail：
`focus-del:DIV/aek:@__n3 → blur-enter → cascade-sr:true/mel:undefined/aek:@__n3 →
r4600:null → walk:/hit:false`。三证：①焦点锚在 **_activeElKey proxy 键域**
（`_k227del.focus()` 走 proxy 臂），`_zwMElFocused` undefined；②R4600 双分支走查均死
——根因＝**模板 content fragment append 不 splice**（div.parentNode 停留
`#document-fragment`，fragment.parentNode=SR、sr.contains(div)=true 均在案）：MEl 分支
parentNode 走查遇 fragment 无 `__zwHandle` 即 break、`__zwFragHostHandle` 兜底不命中；
proxy 分支同因死。③页侧可见 `document.activeElement === DIV`（host retarget 同链死）
——同根因旁证。

**v6 修复（级联判据改双域直查）**：不再依赖 R4600 读数——焦点锚落点由**身份走查**直判：
(a) `_zwMElFocused` 沿 parentNode 链恒等比对 sr（允许 fragment 中继跳）；(b)
`_proxyCache[_activeElKey]` 沿 parentNode 链恒等比对 sr（trail 证链
`>DIV>#document-fragment>#shadow-root/hit:true`）。命中取锚本尊，清焦由既有
`_proxyCache[_activeElKey] === 锚`／`_zwMElFocused === 锚` 两臂承接。trail 剥离后
concat node --check＋bin 特征串 `__k227fwd` 0 净。**disabled 页 1P/0F EXIT=0**（三断言：
eventFired ✓ focusinPropagated ✓ focusoutPropagated ✓，blur 后 document.activeElement
回 BODY）、**label 页 2P/0F EXIT=0** 保持。

## 修复面（part04.js 双臂＋part06.js 一臂）

- **Arm 1（part04 focus() 委派臂，focusable area gate 后）**：委派＋retarget 哨＋host
  补派。FIXME(空 shadow) 注记在案：delegatesFocus host 无可聚焦后代时 focusable area
  判 null（spec focusing steps 应 no-op），本轮回落 host 本体聚焦——无语料钉面。
  FIXME(composed retarget) 注记在案。
- **级联臂（part04 blur() 臂，branch 1 与 `_activeElKey` 守卫之间）**：R4600 读数→
  MEl 身份走查→proxy 键域身份走查三级判据；命中＝blur/focusout@host＋双域清焦＋
  focus_changed/doc_active 同步。
- **Arm 2（part06 `_zwFocusSel` label 臂，祖先走查 miss 分支）**：控件 focus 全序由其
  自身 focus() 路径接管，本臂只做分辨率。
- part03.js 本轮零净变更（临时插桩已字节级还原）。

## 验证（终 bin bf6d8fc9）

- **基线红**（eef627232 bin）：目标页 label-delegatesFocus 2F。
- **修后绿**：目标页 solo **2P/0F EXIT=0**（test1＝Arm 2 直 label 形、test2＝Arm 2 祖先
  走查形、test1→test2 跨 host 焦点转移 R148 全序）；disabled 页 **1P/0F EXIT=0**。
- **钉面零漂**：form-disabled-callback **10P/0F**（EXIT=0）；ElementInternals-setFormValue
  **57P/0F**（EXIT=0，k225/k226 同值）；the-label-element 家族（testharness-html-semantics）
  **102P/0F** 8 页（R4004/R4008 corpus 全绿）；shadow-dom 家族 focus-within-shadow
  **1P/0F**（EXIT=0）。focus-pseudo-on-shadow-host-{1,2,3} 在两家族窗界外（battery 日志
  k226/k227 零出现）＝零 battery 暴露，不构成判读面。
- **电池双轮**（launcher `/tmp/k227-battery-launch-v6.sh` flock 单例＋逐轮 bin md5 内嵌
  断言 bf6d8fc9＋发射前探针页 zz-grep=0 门，TIME_LIMIT=1800；锚 k226-s1 265 键
  ft-sorted）：s1 12:46:40Z 发射 pid 3367559/腿 3367636，12:54:59Z 完成 RC=2（有 Fail
  常态码）＝**17953P/257F/10T·267 键**；GONE=2（label 页双键，刀增益）＋NEWIN=4
  （declarative 4F，已仲裁基座位移）＝**NEWIN(knife)=0 严格**，265−2+4=267 算术闭合，
  disabled 页零出现（v6 修复电池生效面）；s2 双轮同键复核见补记。

## 电池（v6 双轮＋基座位移仲裁）

v1 电池（bin `30999649`，12:02Z/12:12Z）：锚 k226-s1 265 键。GONE=2（目标页双键，刀
增益）；NEWIN=6：disabled 页（刀域真回归，v4-v6 修复）；declarative-shadow-dom-opt-in
4F＋property-reflection-idl-setters Timeout×1（s1 有 s2 无＝wobble）——k226 电池
（10:47Z-11:17Z）三页全 Pass 在案，但 k226 bin 建于 eef627232（r2000 DOCTYPE standards
语义，11:23Z 落库）之前＝基座位移候选面，declarative 4 子测（DOMParser/document.write/
iframe×2）恰为 parsing 语义敏感形。

**declarative 4F stash 仲裁（已裁决：非刀因）**：scoped stash part04/part06 → 重建
无刀 bin `a09ab5e0`（现 HEAD 字节，含 r2000）→ solo declarative 页：同 4F（DOMParser
historical／document.write Shadow root NOT FOUND／iframe×2）＋canvas wrapper F＋整页
Timeout（solo 语境多 2 行＝语境浮动带）；knife bin `bf6d8fc9` 同语境 solo 对比——
F/T 键集 comm **恒等（零差）**＝4F 全额基座归因（eef627232 r2000 DOCTYPE standards
语义），刀贡献零。stash pop＋重建 bf6d8fc9 字节恒等复证。

v6 双轮（launcher `/tmp/k227-battery-launch-v6.sh`，两轮 BIN-MD5 断言 bf6d8fc9 均过；
s2 轮 make 重建 35.18s 后 bin md5 恒等复证）：**s1 12:46:40Z 发射 pid=3367559，
17953P/257F/10T·267 键，12:54:59Z BATTERY-DONE（RC=2＝有 Fail 常态退出码）**——
GONE=2（label 页双键，刀增益）、NEWIN=declarative 4F（仲裁基座面，非刀因），
disabled 页零 NEWIN（v4-v6 修复保绿）、property-reflection Timeout 未复现（v1 轮
wobble 定谳收口）。

**s2 终判（13:05:36Z BATTERY-DONE EXIT=0，17680P/256F/11T·267 键）**：GONE 双轮同键
（label 页双键恒在）；NEWIN 双轮同键（declarative 4F 恒在）；disabled 页两轮零出现；
s1↔s2 漂移恰 1 页＝`property-reflection.html`（s1 `.labels` 1F ↔ s2 整页 Timeout，
267=267 键数守恒＝同页时敏 wobble 互换形——k225 记录 proprefl 同 bin 翻侧同族先例，
非刀域；`.labels` 为 k226 锚内既有红键〔s1 亦红在锚〕，s2 整页 Timeout 将该子测键替换
为 Timeout 键＝GONE s2 含它属吞并非修复——后续轮判读该页漂移按 wobble 页处理勿归刀）。
**双轮终判：GONE(knife)=2、NEWIN(knife)=0 严格、T 10 锚稳（s2 +1＝
wobble 页）**；P 浮动 s1 +823/s2 +550（gethtml 截断带＋label 增益＋declarative 环境
形，不入判读）。

## 残面清单（k228 候选兼核）

1. UA 指针 click target=label 本体不经 R4004 激活转发（bubble 循环不含 target 站——
   spec activation behaviour 应转发；k226 前例 R4008 只覆盖 dispatchEvent/宿主 Activate
   豁免形，无到达路径）。附：t10 label.click() API 形转发已发生（`D:#cc3` trail）但合成
   click 不迁移焦点＝spec/Chromium 同形非缺陷。
2. **模板 content fragment append 不 splice**（append 根缺陷，k228 候选——本刀 disabled
   页靠双域身份走查绕行非根修）：div.parentNode 停留 fragment、R4600 MEl/proxy 两分支
   走查死、document.activeElement 返回 DIV 非 host retarget、sr.activeElement stale
   null 同根因。根修＝append(fragment) splice 子节点（真 DOM 语义），broad blast radius
   需独立刀+电池仲裁。
3. Arm 1 FIXME：delegatesFocus host 空无可聚焦后代回落 host 本体聚焦（spec focusing
   steps 应 no-op）。
4. FIXME(composed retarget)：composed 站派发落地后移除 host 补派。
