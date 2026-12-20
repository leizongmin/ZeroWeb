# s10k130 · 刀117c 电池判读（ElementInternals ARIAMixin 期2）

- 日期：2026-12-01（电池 solo+domparsing 00:07Z 首射；dom 起七腿 00:09–00:34Z 续射；
  dom 腿 00:35Z 单独重跑）
- 基线锚：`/tmp/k117b-leg-*.log`（post-k117b，紧邻上一刀判读态——零 carryover 域）
- 发射头自证：HEAD=f7ea7e394，P03=`b9b9be15f9c8`、P204=`18e4882f2f8e` md5 断言过，
  BIN_MD5=`d73b7f8073ee`（=f7ea7e394 树＋刀117c 两文件工作树面；钉编译后冻结拷贝）。
- 钉：part204 六测全绿（`cargo test -p zero-engine --release --lib -- k117`，test-guard
  --compile-first 包裹；11 匹配含既往 k11* 面零扰动）。⑥号钉＝ARIAMixin 委托面
  （inherits 语义/roundtrip/CEReactions/负断言/tentative/原型共享）。钉首跑 proto:false
  ＝钉自身 JS 错（两个 getOwnPropertyDescriptor 各返新对象 === 恒 false），刀面无涉；
  修为 get 函数身份比较后 11/11。

## 刀面

- part03.js +58：①`_ceInternalsHost` WeakMap（internals object → 宿主元素 proxy）②
  `_k117AriaNames` 52 名清单（role＋主页面 48 aria*〔含 ariaErrorMessageElements 复数〕；
  assert_inherits 49 案含 role）
  ＋tentative 3 名 ariaColIndexText/ariaDescription/ariaRowIndexText；`ariaErrorMessageElement`
  单数 spec 不存在严禁入列）③`_zwInstallInternalsAria117()` 惰性安装（首调 attachInternals
  时向 `ElementInternals.prototype` defineProperty 52 访问器，get/set 经
  `_ceInternalsHost.get(this)` 取宿主 proxy 后全委托既有 k115 反射面——get trap
  aria/role 臂＋set trap k115 sink〔内容属性＋CEReactions〕；part16 自包含 IIFE 不可达
  part03 闭包故取惰性形态）④`_zwAttachInternals117` 内 `set`＋`install` 两行接线。
- part204 +55/−2：钉⑥ `internals_aria_mixin_k117c`（八段断言）。

## 判据页语义定谳

`assert_inherits` 要求成员在原型链非 own → 必须 prototype 安装；页面 TestElement ctor
内 attachInternals → 惰性安装时机被页面自然触发。负断言
`'ariaErrorMessageElement' in element.internals === false` 依赖单数名缺席（复数
`ariaErrorMessageElements` 为 ARIA Element Reflection spec 真名，在列且 Pass）。

## 电池判读（F/T multiset，LC_ALL=C awk 提取＋LC_ALL=C sort）

| 腿 | base F/T | post F/T | REMOVED | ADDED | P base→post |
|---|---|---|---|---|---|
| solo | 7 | 7 | 0 | 0 | 恒等 |
| domparsing | 118 | 118 | 0 | 0 | 恒等 |
| dom | 11 | 11 | 0 | 0 | 60190→60136 |
| quirks | 35 | 35 | 0 | 0 | 恒等 |
| **wc** | **905** | **853** | **52** | **0** | 17848→17971 |
| domxpath | 1 | 1 | 0 | 0 | 恒等 |
| trusted-types | 33 | 33 | 0 | 0 | 恒等 |
| sanitizer-api | 5 | 5 | 0 | 0 | 恒等 |
| reftest | — | — | EXIT=0 | — | 725/725（Layout 521＋Text 204），F/T=0 |

R=52 恒等闭合：ElementInternals-accessibility 49＋tentative 3，逐行恰两靶页
assert_inherits 族（`<X> is defined in ElementInternals`）。A=0。T 11=11。

P 对账：ΔP=+123 ＝ 真增益 +52（两靶页翻面）＋ gethtml.html +71（3490→3561，巨页
截断抖动已知噪声带，与 k117b 电池 −91 同族）；裸桶其余页（reference-target 三 tentative
2910×3、declarative-shadow-dom-attachment 654、reflect-html-for 326、attach-shadow-non-html
304、template-content 216）逐页恒等；join 全页普查唯一动页即 accessibility 1→50。
零意外动页＝零副作用面。

## 运维注记

- 首射 dom 腿 0 字节即死（rc=1、无输出、2 分钟；兄弟席 ZeroWeb-2 k194 css 语料腿并发窗
  ＝疑似并发负载启动期死，非刀面——solo/domparsing 先行两腿与后行 quirks→ref 七腿同
  bin 全绿）。dom 腿单独重跑（同冻结 bin＋md5 断言，00:35–00:46Z 完跑）＝**F/T multiset
  RM=0/AD=0 逐键恒等**；首射判读中间态「dom 11F 全消失」＝空日志伪影（judge 对空 post
  log 全算 REMOVED），multiset 判读前先核 post log 非空。
- 会话重启杀 CC 后台链：电池续射改 setsid+nohup+disown 脱离（本轮七腿完跑验证有效）。

## census

k117b 后 **82,435P**；本刀净 +52（52 翻面＋零回潮＋零意外 Pass 转 F）→ **82,487P，
距 DC-3 校准线 ≥94,093 余 11,606**。

## 残面（wc 853F 构成增量，期2 后续输入）

- form-associated 生命周期面 ~9（setFormValue/setValidity/labels/validation，期2 续）
- behaviors({behaviors}) 实验扩展 6（tentative，挂起不刀）
- :state() selector 残 5＋nth-of 残（Rust selector 域独立刀）
- HTMLElement-attachInternals 残 3（parser/plain-XML/sel-form 域方法缺席）
- declarative-avail 1（declarative shadowRoot hydrate）；registries 3（scoped upgrade）
- ElementInternals-behavior-accessibility.tentative Unsupported（behaviors 域，不入 F 账）
- element-internals-aria-element-reflection Unsupported（form-associated 域整页不支持声明）
