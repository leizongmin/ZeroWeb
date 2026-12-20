# s10k129 · 刀117b 电池判读（attachInternals/ElementInternals 期1 ＋ WC-M1 new 路径体双执行修复）

- 日期：2026-12-01（电池 23:18–23:52Z，34 分钟，九腿）
- 基线锚：`/tmp/k114-leg-*.log`（post-k114'，早于 k115/k108/k116 落库——判读含三方 carryover 分解）
- 发射头自证：HEAD=50fb6fea4（rebase 并入 k108 三提交后），SHIM P02/P03/P04/P05/P16 五面 md5 断言过，
  BIN_MD5=`9483dc6d98a53cccb7d7e256c4ce2315`（=k117b 刀面＋兄弟席 part02 WIP 字节 f9d58791；
  发射后兄弟席在本 clone 将 part02 原字节提交为 c6ae90ffb——**bin == 现 HEAD＋本刀面，零漂移**）。
- 钉：part204_k117b_element_internals_pins.rs 五测全绿（`cargo test -p zero-engine --release --lib -- k117b`，
  test-guard 包裹；⑤号钉＝new 路径体单执行回归钉）。

## 刀面

- part03.js +124/−2：①`_zwAttachInternals117` CE 机器块（检查序列：customized built-in is 内容属性 →
  NotSupportedError；`_ceEntryFor` 反查 null → NotSupportedError；disabledFeatures 'internals'
  ASCII case-sensitive → NotSupportedError；`_ceUpgraded` 章门近似 construction-stack-empty；
  `_ceInternalsAttached` 章 once-only；internals 对象＝shadowRoot 直读〔`_shadowHandleMeta.availInternals`
  available-to-internals 旗〕＋states CustomStateSet Set 子类）②`_zwCeNewInFlight` 体抑制章
  （WC-M1 分支置位/finally 清＋`_ceRunCtor` 入口章内只盖章挂原型不跑体）。
- part04.js +6：get trap `attachInternals` 臂。
- part05.js +6/−1：`_shadowHandleMeta` 记 `availInternals` 尾字段。
- part16-interface-proto.js +27：ElementInternals/CustomStateSet 全局接口（Illegal constructor 形；
  CustomStateSet.prototype=Object.create(Set.prototype)＋@@toStringTag）。
- bridge_tests.rs +6：part204 注册。

## new 路径体双执行定谳（probe 三连，判读后已删）

`new klass()` 每实例 ctor 体执行**两遍**且同一元素：`_ceRunCtor` 嵌套 `new ctor()` 全体执行一遍
（super() 消费 `_zwCeExisting`），WC-M1 createElement 返回后外层 ctor 链体再执行一遍（probe3 实证
RLOG `sameObj=true`＋attrs 跨 run 持久＋HLOG 每 new 双 hook）。attachInternals once-only 不变量首
run 盖章次 run 误抛 already-called＝states 判据页 4F 全灭根因；行为学影响不止本刀：behaviors 页
accidental-pass 翻真断言、registries/accessibility/form-associated 五族页**整页 Timeout 死锁**（双
体内 setup 异常使 harness 悬挂）。修＝spec custom-elements.html#concept-custom-element-construction
（base ctor 建元素时 ctor 已在执行栈，construction stack 禁重入）。createElement/upgrade 路径不变
（pin ⑤ allruns:4 断言每元素恰 1）。

## 电池判读（F/T multiset，LC_ALL=C awk 提取）

| 腿 | base F/T | post F/T | REMOVED | ADDED | P base→post |
|---|---|---|---|---|---|
| solo | 7 | 7 | 0 | 0 | 2710→2710 |
| domparsing | 143 | 118 | 25 | 0 | 1403→1428 |
| dom | 11 | 11 | 0 | 0 | 60265→60190 |
| quirks | 35 | 35 | 0 | 0 | 40→40 |
| **wc** | **918** | **905** | **85** | **72** | 17864→17848 |
| domxpath | 1 | 1 | 0 | 0 | 126→126 |
| trusted-types | 33 | 33 | 0 | 0 | 2289→2289 |
| sanitizer-api | 5 | 5 | 0 | 0 | 773→773 |
| reftest | — | — | EXIT=0 | — | 725/725（Layout 521＋Text 204），0 FAIL |

归因分解（R=85 恒等闭合）：

- **56 ＝ 刀115 carryover**（AriaMixin 两页，基线 k114 早于 k115 落库；k115 已 census +56，不计本刀）。
- **1 ＝ 刀108-in-base confound**（shadow-dom/reference-target beforetoggle 传播——k108 ToggleEvent/
  AT_TARGET 站语义面，k108 已收账，不计本刀）。
- **8 ＝ 整页 Timeout 消除**（ElementInternals-accessibility ×2／form-associated ×4／
  CustomElementRegistry-upgrade／declarative-shadow-dom-available-to-element-internals——双体执行
  死锁面，页面自 Timeout 悬挂转为完整跑完）。
- **20 ＝ 真实 Fail→Pass**：element-internals-shadowroot 7／ElementInternals-states 4／
  state-css-selector 5（:state() selector 面被 ctor 双执行 setup 死掩蔽，现在真过）／
  HTMLElement-attachInternals 1（customized built-in）／microtasks-and-constructors 1（new 路径
  微任务序——体抑制直接 spec 收益）／state-css-selector-nth-of 1／behaviors accepts-empty 1。

A=72 恒等闭合（全部为揭幕面——Timeout/setup 死页面开跑后真实子测面首次执行）：
ElementInternals-accessibility +49＋tentative +3（aria* IDL 定义面＝期2）／behaviors +6
（attachInternals({behaviors}) 实验扩展校验，tentative）／form-associated +5+2+2（setFormValue/
labels/validation＝期2）／registries +3（scoped registry upgrade 面）／declarative-avail +1
（declarative shadowRoot hydrate＝期2）／nth-of +1（消息翻转对）。

P 对账：wc ΔP=−16 ＝ gethtml.html −91（截断噪声）＋k115 carryover +56＋本刀真增益 +23＋behaviors
accidental-pass 转真断言 −6（余数 ±2 在头 8 截断带内）；dom ΔP=−75 ＝ Range-mutations 双页截断落位
（F 集恒等，已知噪声）；domparsing +25 ＝ 兄弟席 k116 刀面（bin 含已提交 part02，k116 census 已计）。
F multiset 为权威账。

## census

s10k120 权威 82,257P 基线系：k116 收账后 **82,418P**（4210ac2c9）；本刀净 +17（真增益 +23 − behaviors
tentative 意外 Pass 转真断言 −6）→ **82,435P，距 DC-3 校准线 ≥94,093 余 11,658**。

## 残面（wc 905F 构成，期2/独立刀输入）

- ElementInternals aria* IDL 定义面 ~52（accessibility 两页，期2 首选）
- form-associated 生命周期面 ~9（setFormValue/setValidity/labels/validation，期2）
- behaviors({behaviors}) 实验扩展 6（tentative，不在 conformance 线内，挂起不刀）
- :state() selector 残 5＋nth-of 残（Rust selector/样式域独立刀）
- HTMLElement-attachInternals 残 3（parser/plain-XML/sel-form 域方法缺席）
- declarative-avail 1（declarative shadowRoot hydrate）；registries 3（scoped upgrade）
