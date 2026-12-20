# s10k144 · 刀122c 判读：innerHTML 重建臂 createElement option 域传递 + 模板 contents null 域 + R90 trap 槽门

**日期**：2026-12-02（刀122b 收账续轮；目标域 custom-elements/registries 簇 Element-innerHTML/ShadowRoot-innerHTML/Document-createElement(NS) 面群）

## 机制定谳（三处 surgical；fresh-parse walk 设计证伪弃用）

1. **重建臂域传递**（part03 `_wcRebuildAsHandle` createElement 处）：本地 plain 子树→真 handle wrapper 重建（刀⑧续既有臂）的 createElement 按 fragment 解析上下文域调用——`ctxReg` undefined＝缺省域（主文档解析/克隆/adopt 重建面）走原 plain 调用零 delta；scoped 实例经 createElement option（whatwg/html#10854）走 `_zwDocCreateElementFor` 既有条目表升级（`_ceRunCtor` 全语义：章/原型/初始 attr 派发，s9-registries 刀①同臂）；null 印记经显式 null option 抑制全局升级（刀⑧续 31217 FIXME 钉面落地）。
2. **模板 contents null 域**（part03 同函数 kids 递归）：TEMPLATE 子树重建域改 `_ZW_CE_NULL_REG`——本地视图约定模板 childNodes 即 contents（R167），spec contents owner document 无 browsing context → 文档 registry null（嵌套模板递归同域；模板元素自身仍按容器 ctxReg 域重建）。
3. **R90 getPrototypeOf trap 槽门**（part05 trap 内 `_r90Ctor` 计算后）：显式 own 槽优先于全局原型路由（spec appropriate registry 恒 own 槽显式值，无全局回落）——null 印记（createElement 显式 null／重建 null 域产物／null 域 DSR）与 scoped 实例印不得被 R90 全局 ctor 原型路由劫持；hyphen 名（合法 CE 名形状）建前/未升级落 `HTMLElement.prototype`（spec valid custom element name 元素接口），非 hyphen 名不进门保持 HTMLUnknownElement 桶；文档默认全局印（刀⑧ own-stamp）与无槽保持既有路由零变化。门＝`__zwCeScopedActive || _zwCePageHasParseStamp()`（plain 页零查表零行为变化）；`_proxyCache` 消零 purge 窗口 fail-open 自愈（旧行为）。

**walk 设计证伪记录**：初版 `_zwCeFreshParseWalk`（part03 本地 MEl 产物盖章＋升级＋part04 innerHTML/IAH/outerHTML hook＋part06 CCF hook）三轮探针（P1 gate/P2 resolve 正常、P3 槽印生效但 instanceof 假）→ P7 intentional-fail DUMP 定谳 `sameIdentity:false`＋`runok:fin=true`——walk 对象≠页面对象（`_zwFragmentAdded` 本地 MEl 镜像 vs 页侧 `_makeProxy` sel/handle 键控缓存代理），盖章打在页侧永不可见对象上＝方案性死路；整体删除改重建臂三处 surgical（hook 残留悬空花括号经 `git checkout --` 整文件恢复）。

## 判读链（探针页 zz-k122c-probe／zz-k122c-diag，用后即删）

P3 scoped 重建升级（div{KREG} innerHTML x-probe-b → instanceof XPB）✓；P4 null 域抑制（div{null} innerHTML x-probe-a → NOT instanceof）✓；P5 createElement null option（首版失败→定位 trap 无 slot 咨询，trap 门后 ✓）；P6 createElement scoped option ✓；P7 null option 内省（intentional fail 指纹面：slot null 已落＋proto 判别＋impl 指纹）。SR face 3 回潮记录：trap 门首版对 hyphen 名抑制路由后落 HTMLUnknownElement 桶 → 补 hyphen→HTMLElement.prototype 分支（同页 face 73 'someelement' unknown 桶零回归保护）。

**build10 扩门定谳**（diag 页 A-D intentional-fail DUMP）：首版门挂 `_r90Ctor &&` 真值分支——全局查无定义的 hyphen 名（scoped-only 定义候选 x-pc-b／从未定义 x-pc-never）`_r90Ctor=null` 门永不咨询落 unknown 桶（DUMP-A/B proto=HTMLUnknownElement reg=null 实证；电池 SR face 3 过＝'some-element' 全局有定义真值进门，掩盖此域）；扩门＝咨询域含 `_r90Ctor || hyphen 形`（spec valid custom element name 未升级候选原型 HTMLElement 恒成立）→ DUMP-A/B 翻 HTMLElement+reg=null ✓；C/D（plain 路径无槽域未定义 hyphen）保持 unknown 桶＝既有行为，刀界外 custody（plain 页全局 proto 路由改域属另一刀，需全量 corpus 验证）。

## registries 集群电池（corpus-only tally）

腿命令：`timeout 1500 ./target/test-guard --per-proc-mem 4 --total-mem 8 --time-limit 1440 -- <bin> testharness-web-components "registries/"`；B 臂 /tmp 冻结字节（发射窗漂移免疫）；A 臂＝刀122b 电池 B 臂既有 log（`21b2eb36`＝现 HEAD 8503ecd5b 码域，docs-only 差）。

| 臂 | bin md5 | P | F | T | 备注 |
|---|---|---|---|---|---|
| A（HEAD/刀122b） | `21b2eb36…` | 2286 | 89 | 0 | 判读 log `/tmp/k122b-cluster-B.log` |
| Bv1（刀122c build9 窄门） | `eae7f9f6…` | 2304 | 71 | 0 | provisional——扩门前字节，判读作废留档 |
| **B（刀122c build10 终版）** | `17b3a521…` | **2305** | **70** | **0** | 双臂尾页同名（ShadowRoot-init-customElementRegistry）＝全程跑完 |

判读（`/tmp/k122c-cluster-B2.log` vs `/tmp/k122b-cluster-B.log`）：ΔP＝2305−2286＝**+19**、ΔF＝89−70＝**−19** 算术闭合；F 集 comm＝A-only **19 行**七页分布——`Document-importNode.html` 8（DSR shadow host 两面＋克隆 registry 三面＋options 四 arity 面）、`Element-innerHTML.html` 3（disconnected/inserted/nested-descendants scoped 面）、`ShadowRoot-innerHTML.html` 3（connected/scoped/template 面）、`Document-createElement.html` 1＋`Document-createElementNS.html` 1（no-matching-definition 面）、`constructor-reentry-with-different-definition.html` 2（upgrade re-entry before/after super）、`scoped-registry-initialize-upgrades.html` 1（initialize upgrades already initialized——build10 扩门 bonus）；B-only **0 行＝REG=0**；T 双臂恒 0。

**双语境注记**（同 bin 同页电池 0F vs solo 5F）：importNode/Element-innerHTML 在电池语境（同进程页序，前序页全局 define/旗标状态泄漏）全绿而 solo 语境仍 5F——分歧 A 臂已存在（battery A2 8F ⊃ solo 5F 集非截断可解释）＝既有语境敏感非本刀引入；配对电池同序同语境＝census 权威，solo 全显示＝custody 权威。

## 消费面 31 页 solo 集群核验（REG 辅证）

31 页（registries 全目录）逐一 solo（build9 窄门字节）＋F 名 comm vs 电池 A 臂：**NEWF=0 全 31 页**；FIXED 面＝电池 FIXED 19 行同源（Document-createElement/createElementNS no-def 面与 constructor-reentry upgrade re-entry 面在 solo 语境亦翻绿；initialize-upgrades bonus 面在 build10 solo 语境亦翻绿）。零失败页零漂移（element-mutation 15P、ShadowRoot-init-customElementRegistry 12P、define 70P、valid-custom-element-names 1975P 等恒等）。

## 验证汇总

- solo（终版 bin build10）：`Element-innerHTML.html` 7P/5F（A 臂 solo 8F；残余 5F＝2 DSR clonable 克隆转移＋2 CCF fragment.querySelector＋1 `document.customElementRegistry` getter，挂账）；`ShadowRoot-innerHTML.html` 4P/0F rc=0（基线 3F，整页绿）；`Document-importNode.html` 15P/5F（solo 语境恒等，电池语境 0F——见双语境注记）；`scoped-registry-initialize-upgrades.html` 6P/6F（build10 扩门 solo 语境亦 −1，对应电池 bonus 面）。
- 钉测＋lib 门：part210（刀122c 10 面：w1-w6 机制面＋w7-w10 零回归面）随全量 lib 门单跑判定（首射 build9 字节 w4/w9 翻红→w4＝扩门根因定谳链（见判读链）、w9＝钉面超射订正为 corpus 验证形；build10 终判 `/tmp/k122c-libgate-b10.log`）。
- fmt／clippy：净（`cargo fmt --all -- --check` rc=0 零 diff＝`/tmp/k122c-fmt.log` 空输出；`cargo clippy -p zero-engine --all-targets -- -D warnings` rc=0 Finished 零告警＝`/tmp/k122c-clippy.log` 9.31s＋收尾轮 cached 0.19s 复证；两者均晚于末次源码编辑 08:16＝build10 终版源码态字节绑定有效）。
- census（刀122b 权威 82,920P 基）：82,920 + 19 = **82,939P，距 DC-3 校准线 ≥94,093 余 11,154**（B 臂实测 2305P/70F 闭合，定稿）。

## 挂账更新（刀122d custody）

- Element-innerHTML 5F：DSR clonable 克隆转移（`host.cloneNode(true).shadowRoot` null——F4 DSR SR carriage）＋CCF fragment.querySelector API＋`document.customElementRegistry` getter（expected 侧即 null）。
- importNode solo 语境 5F：4 模板克隆 face（k122b pairing walk 域，可选 part06 importNode 克隆臂 ctx 传递）＋1 preserve-null-ness crash。
- scoped-registry-append 9F／define-upgrade-criteria 9F／CustomElementRegistry-initialize 8F／initialize-upgrades 6F／define-upgrade-order 7F／upgrade 5F／CustomElementRegistry-upgrade 3F／constructor-reentry 残余 2F（direct constructor call re-entry）／createElement 2F＋createElementNS 2F；章替换（重升级 ctor 体真实执行——122b FIXME 本刀未触）；per-document 残余 1F；attribute.html 残余 1F；E7 mock createElement option FIXME。
- plain 路径未定义 hyphen proto（无槽域 HTMLUnknownElement 桶，spec 应 HTMLElement）＝既有全局 proto 路由缺口，diag C/D 实证；改域涉 plain 全页行为须独立刀＋全量 corpus 验证。
- 探针页 zz-k122c-probe／zz-k122c-diag 已删（电池前，raw P 污染防护）；part210 钉测为常驻载体。

## 字节绑定

- A 臂 `21b2eb36f6c54d076559e32822ea8a21`（刀122b 提交树码域＝HEAD 8503ecd5b，判读 log `/tmp/k122b-cluster-B.log`）；B 臂 `17b3a5215ce953c6419224fde7218078`（/tmp/k122c-arm.bin build10，判读 log `/tmp/k122c-cluster-B2.log`；build9 `eae7f9f6…` provisional 簇 2304P/71F 判读作废留档）。
- 字节窗：`/tmp/NOTICE-k122c-byte-window-s10k144.txt`（WINDOW CLOSED 终版——walk 时代 `a1916d47…`/`ca755013…` 与 build9 `eae7f9f6…` 判读作废声明在案）。
