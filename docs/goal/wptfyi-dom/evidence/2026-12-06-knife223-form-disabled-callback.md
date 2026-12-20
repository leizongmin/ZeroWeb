# 刀k223：formDisabledCallback 状态机簇——form-disabled-callback 8F→1F＝7 键 GONE

刀面 bin `321c36a12c5d5883a285faf1ffb042ba`（/tmp/k223-fix-final.bin；launcher WANT_MD5
内嵌断言锚定；s2 make 重建后 md5 恒等＝净树复验字节闭合）。
锚：k222-s1 **17440P/269F/11T（F∪T 280 键）**，`/tmp/k222-s1-ft-sorted.txt`。

## 刀面（part03.js ＋ part04.js ＋ part05.js）

**状态机核心（part03）**：`_zwCeFaceDisabledState117`（own `disabled` 属性 → FIELDSET
祖先链走查（disabled FIELDSET＋first-legend 豁免）＋cut 边界语义：el===cutEl→false、
链走查含 cutEl 停——预 unlink 语境判态正确性）＋`_ceFormDisabledSeen117` WeakMap seen 门
＋`_zwCeFormDisabledNotify117`（isFace 门→state→changed＝`seen===undefined ? state===true
: state!==seen`→`_ceFormDisabledSeen117.set`→proto.formDisabledCallback 派发）
＋`_zwCeSweepFormDisabled117`（登记表逐元素 notify，cutEl 透传）。
https://html.spec.whatwg.org/multipage/custom-elements.html#form-associated-custom-element
（FACE disabled state 步：insertion/attribute/removal/disconnection 触发面）

**派发站（part03）**：①`_ceRunCtorInner` 升级尾 register＋formAssocNotify＋formDisabledNotify
（create-face 升级不进共享尾的盲区同修——createElement CE 产物升级路径归位）；②connect 臂
notify（`!_ceAO` 门）；③disconnect 根粒度 sweep（`_ceApplyConn` rootProxy 级，per-node 臂
删除——预 unlink 语境 per-node 判态用旧链恒错，设计自纠）；④`_faTail117` setAttribute
disabled 分支＋`_zwMElRemoveAttribute` removeAttribute disabled 分支（plain funnel 尾）；
⑤plain submit FACE 分支 state 门（disabled FACE 不提供 submit entry）＋Element.matches
`:disabled`/`:enabled` FACE 裸形臂（part03 matches 臂＋part04 wrapper 伪类臂双世界）。

**精确派发判别器（part03 `__zwCeRm223`）**：`control.remove()` 触发两次 `_ceApplyConn`
（trap 臂 PRE-unlink——parentNode 未清；host reactive 臂 POST-unlink）→ 双派发假序列
`[T,F,T,F,T,F,T]`（期望 `[T,F,T,F,T]`）。修复＝remove() pre-unlink 站置 `__zwCeRm223` 章
（16563-16565 state walk cut-gate 旗标项：`!el.parentNode || el.__zwCeRm223 === true`），
insert 臂消费并清章（20246-20247 读后置 false）——PRE-unlink call#1 章 true→sweep 派 F
后臂消费跳过陈旧 re-observe；POST-unlink call#2 章 false 静默；detached re-append
（pconn=false connect 臂跳过）insert 臂 fire T。solo 终序列 `[T,F,T,F,T]` 精确（探针 u1
五步快照 s0-s5 定谳）。

**旁路面三钩（bypass map 落地）**：parsed 元素带 sel/handle 章走融合视图，写路径绕过
plain funnel——①part05 IDL boolean 臂尾（`__zw_set_attr_handle`/`__zw_remove_attr_handle`
直写站 `p === 'disabled'`：写后 notify＋sweep，seen 门吸收无变迁）；②part04 wrapper
setAttribute 尾（post-write、s197 钩后）＋removeAttribute 尾（post-removal）同形钩；
③part05 remove 分支同钩。诊断期 trace 定谳：`fieldset.disabled=true` 全程无 funnel 标记
（F[/F0[ 双臂零命中）＝IDL 臂旁路铁证；create-face 产物无升级尾 N 标记＝登记盲区铁证。

**trap submit entry 臂（part04 16295 区）**：entry loop FACE 值臂（state 门 disabled
跳过＋string（需 name）＋Blob（`_zwFdEntry` 三元组，filename 取 state 值回落 Blob.name）
＋FormData（展开忽略 name）——raw 值形，归一在 `_encPair`/`_normNL` 面，与内建控件臂同
约定；`_normNL120` 为 `_zwFormSubmitPlain120` 函数局部名不可跨 part 引用，设计时规避）。

## 探针链定谳（探针页判读后删净：`find wpt-data/custom-elements -name 'zz-*'` = 0）

- **三旁路 trace（zz-k223-a/p1，`__zwK223Dbg` 字符串累加器插桩——fix bin 内 grep = 0）**：
  trace `N0/u-S(1)N0/u-N0/u-` 分解＝ctl 升级尾＋removeAttribute sweep＋dd/ee 升级尾，
  c1（create-face）无 N＝升级尾盲区；`fieldset.disabled=true` 无 funnel 标记＝IDL 臂旁路。
- **u1 五步快照（test2 逐步）**：`s0=[] s1=[T] s2=[T,F] s3=[T,F,T] s4=[T,F,T,F,T,F]
  s5=[T,F,T,F,T,F,T]` 期望 `[T,F,T,F,T]`——remove() 双 `_ceApplyConn` 双派发定谳＝
  `__zwCeRm223` 章判别器处方输入；修复后五步精确。
- **t1（test4 submit walk）**：`T1 n=0 inclD=-1 inclE=-1 q=`——submit 探针页 parsed
  控件经 `insertAdjacentHTML('afterbegin')` 构造**从未 CE 升级**（无 ctor→无
  setFormValue→walk CE 臂 `_ceUpgraded.get` 排除→entries 空）。launcher 头注
  「wrapper-view FACE identity split」假设订正：真根因＝body-afterbegin fragment 路由
  CE 升级 hydration 缺口（k224 靶）。
- **solo 迭代终态**：纯机制 bin f561f4bf 7P/3F（缺旁路钩）→ v5-v7 8P/2F（test1 翻）→
  终版 321c36a1 **9P/1F**（仅 submit-entry 留红）。

## 电池判读（launcher 单例 flock＋WANT_MD5 内嵌断言＋TIME_LIMIT=1800 双轮；锚 k222-s1）

**s1 = 17354P/269F/10T（279 键）；s2 = 16921P/269F/10T（279 键）。**
launcher `/tmp/k223-battery-launch.sh`（16:32:20Z–16:41:03Z→16:50:37Z EXIT=0，双轮
BIN-MD5 断言恒等 321c36a1；s2 make 重建（strip-revert 波 mtime bump）产出**同 md5**
＝净树复验字节恒等，双轮同字节判读域）。F∪T comm s1↔s2 **空集**（双轮键集恒等）。
提取式 LC_ALL=C awk 保前缀（状态词保留）；grep 对电池日志静默零输出再犯一次
（`grep -c form-disabled-callback` 假零 → awk 复取 10 行；wptlog-grep 教训在册）。

对 k222-s1 锚 comm（双轮同结果）：

- **GONE=7 与发射前预测精确一致**：form-disabled-callback.html Adding/removing disabled
  content attribute＋Relationship with FIELDSET＋Upgrading＋Toggling CE-attr-in-fieldset
  ＋Toggling fieldset.disabled-on-disabled-FACE＋clone/append＋clone。
  launcher 头注把「A disabled FACE should not provide an entry」误列入 7 键（该键锚态
  已是 Pass）——cosmetic，计数与实际 comm 键集一致（7 fdc＋1 wobble Timeout＝8 GONE）。
- **NEWIN 严格门过（语料 NEWIN=0）**：comm NEWIN=7 键**全部**落 zz-k223-* 探针页
  （探针 assert_true 故意 Fail 形 2P/7F；探针页本轮未按协议在发射前删净——发射窗
  协调偏差，判读按页分解吸收，语料面零污染）。
- **property-reflection-imperative-setup 整页 Timeout 摆动**：锚 2689P＋1T → 本轮双轮
  2700P 完成（+11P/−1T）＝k222-s2 同页已复位同族（wallclock-contention 在册 wobble，
  非刀效；真子测零丢失）。
- **ΔP 双轮精确闭合**：
  - s1 对锚 −86 = +7（GONE 翻绿）＋11（imperative-setup 2689→2700 完成）＋2（zz 探针
    Pass）−106（gethtml 3071→2965 截断）✓
  - s2 对锚 −519 = +7＋11＋2 −539（gethtml 3071→2532）✓（gethtml 深度三轮 3071/2965/2532
    ＝在册巨页截断摆动带，k222 记 3384/3071/3427 同族；除 gethtml 外 s1↔s2 全页行数
    逐页恒等）。
- **census 记账 +7**（92,522 → **92,529**；DC-3 ≥94,093 余 1,564）：仅 GONE 7 键稳定
  翻绿；截断深度摆动、Timeout 完成摆动、探针噪声均不记账。
- **双席独立判读收敛**：同 rally 双执行体（NOTICE/REPLY/VSEAT /tmp 协调信道）独立提取
  ——本席 comm（280 锚 vs s1 279）与对席 VSEAT 16:45 判读键集/闭合算术恒等（其闭合
  17440−106+18+2=17354 同式）＝零分歧收口。

## 残面移交 k224+

- **submit-entry 1F（k224 主靶）**：insertAdjacentHTML('afterbegin') fragment 路由
  CE 升级 hydration 缺口（parsed 控件不升级→无 setFormValue→submit walk/FormData 面
  排除）。FormData ctor FACE 值臂（part02 selector `'input, select, textarea, button'`
  不枚举 FACE）同族分离缺口——test 3 vacuous pass 面，hydration 修后需复裁定。
- owner form checkValidity＋`:valid`/`:invalid` CE 臂 2F（k221 图第 4 项原样）。
- delegatesFocus focus 委托链 2F；target-element GC 1F（时敏族在册，低优）。
- pending 窗连接时 FACE 首派缺口（无语料钉面）；engine id 索引重复 id
  tree-order-first 语义缺失（label for= 路 `_zwPlainGetById117` 同型暴露）。
