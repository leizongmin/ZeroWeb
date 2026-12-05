# 刀k214 · custom-elements/reactions 簇 A 收编（HTMLOptionsCollection 5＋HTMLAnchorElement 1＋HTMLOutputElement 2）

日期：2026-12-06 · 语料 pin `31597693` · 执行席 solo 收刀

## 刀面

- `custom-elements/reactions/HTMLOptionsCollection.html` 5F：indexed setter connected/disconnected／add connected／length disconnected／remove disconnected（A1）。
- `custom-elements/reactions/HTMLAnchorElement.html` 1F：text setter disconnectedCallback（A2）。
- `custom-elements/reactions/HTMLOutputElement.html` 2F：value／defaultValue setter disconnectedCallback（A2/A2-output）。
- 挂账（不扩范围）：`HTMLOptionElement.html` 1F 被主文档 CE 跨文档插入 setup 面阻断（A3 跨文档插入升级，另刀）。

## 根因分解

- **A1 plain options 委托集合（part05）**：M-world（iframe plain 视图）`select.options` getter 对主文档（`_k117fMainDoc`）返回 undefined、对 iframe 域只回裸数组——HTMLOptionsCollection 面（length/item/namedItem/add/remove/selectedIndex/索引）缺臂；写侧（length=／[i]=／add／remove）无 k117f 原型连接派发路径。
- **A2 plain IDL setter textContent 委托缺失（part03）**：HTMLAnchorElement.text／HTMLOptionElement.text／HTMLOutputElement.value／HTMLOutputElement.defaultValue 四成员在 plain 世界（MEl 工厂实例 own 槽遮蔽原型，part17 k122 attr kind-1 无供给落 `_k122Slot` no-op 槽）写值不入树——CE 断连派发（String replace all 消费端）无从发生。
- **A2a `_zwTextContentSet` 旧子 CE 断连派发缺失（part03）**：textContent 整替路径（replace all）未对旧元素子做 `_ceApplyConn(child, false)`——trap 117f OUTPUT 臂同款派发在通用 textContent 通道缺席。
- **A2-output 工厂 own value setter 只写脏旗（part03:32574 MEl 工厂）**：OUTPUT 实例 own `value` accessor（k117d era）set 只写 `_zwOutputVal117` 脏旗——实例 own 遮蔽原型与 trap 面，textContent 不写＝A2 output value 单页失败的直接根因（round1 solo 定谳）。

## 实现

- **A1（part05 `_k117fSelCollOf`）**：`_k117fSelCollCache`（WeakMap）＋委托 Proxy——get trap：@@iterator 手写迭代器／非 string `Reflect.get(_t, prop)` 透传／length/item/namedItem 数组化／add→`sel.add(element, before)`／remove→`sel.remove(i)`（必参门）／规范索引 `/^(0|[1-9][0-9]*)$/`／Object.prototype 兜底；set trap：length→`sel.length = value`（k154 面委托）、索引 `_sn > 31` no-op（FIXME 真平台仅截断）、否则 `sel[prop] = value` 委托原型 indexed setter（k117f 派发自带）；has/gOPD（索引 only）；setPrototypeOf→HTMLOptionsCollection.prototype（k162 @@toStringTag 链面）。`options` getter 主文档 undefined、iframe 域走委托（镜像主文档 part03:39939 四 trap 面语义）。
- **A2（part03 k214 IIFE，插 k192 IIFE 收口后）**：`_k214Specs` 四成员原型 setter＝textContent 委托（null→''）；`d && typeof d.set === 'function'` 真实 set 让位门；get 无则补 `get <name>`／SetFunctionName `'set <name>'`。part17 k122 重裹（`if (!d || typeof d.set === 'function') return`）保留——trap 世界零可达（proxy trap 先行供给）。
- **A2a（part03 `_zwTextContentSet`）**：childNodes 整替前逐顶层元素子 `_zwT7EmitHostRemove` ＋ `_ceApplyConn(child, false)`（断开记账读 parentNode 链判树文档——祖先链此刻未拆，派发先于 unlink；try 包裹防非 CE 树异常）。
- **A2-output（part03 MEl 工厂 OUTPUT 臂）**：own value setter 镜像 trap 117f 臂——保留脏旗＋`this.textContent` 写树（断连派发由 A2a 承载）。
- **REG 修复（电池 round-1 捕获后）**：value setter 步① default value override 首写捕获（`_zwOutputDefault117`＝当前后代文本，trap part04:19954 同款）＋工厂新增 own `defaultValue` accessor（getter = override ?? 后代文本；setter = textContent 写）＋`_zwFormResetPlain117` OUTPUT 臂升级为 s206 全套镜像（读 defaultValue→textContent 回写→清 override→清脏旗；读须先于清 override）。

## 关键诊断

- **工厂 own accessor 遮蔽显影（round1）**：k214 原型 IIFE 落地后 solo output value 仍 FAIL（innerHTML 不变）——part16 两文件无成员、宿主 Rust 无引用排除后定位 MEl 工厂（`_m117Tag === 'OUTPUT'` 分支）对实例装 own `value` accessor（k117d era 脏旗实现），own 槽遮蔽原型——原型面刀对工厂实例零可达；修工厂 own setter 后 round2 绿。双世界分工再证：主文档页面可见元素亦走 MEl 工厂实例，trap proxy 面为引擎内部包装（`_makeProxy`）。
- **电池 round-1 捕获真 REG（A2-output 写臂×复位交互）**：`form-reset-callback.html :: formResetCallback ... *after* built-in form control reset algorithms run` NEWIN 红——value setter 新文本写臂落地后，plain 复位臂（k117d 只清脏旗）清旗回落活文本＝'updated' 非 'default'；solo 复现同键 FAIL（2P/1F）定谳真 REG 非摆动，trap s206 臂（override 捕获→复位回写默认层）为正确语义源。修复后 solo round-4 **3P/0F**（先复现后修复证据链齐），output 反应页 **2P/0F** 持绿（override 捕获零回归）。
- **prescreen multiset 伪影**：solo 对同页跑两遍（单页 FILTER＋全目录 FILTER）→ F 键重复 → comm 假 NEWRED；双侧 `sort -u` 去重后 comm 才干净（NEWRED=0）。
- **pgrep 误判兄弟进程**：reftest-upstream pids cmdline 相对路径同字样——按 `/proc/<pid>/exe`＋cwd 核出兄弟 clone（ZeroWeb-2），非本 clone 无 ETXTBSY 险。

## REG 风险面清单

1. `_zwTextContentSet` 旧子断连派发＝全元素 textContent 写路径通用面（任何含 CE 元素子的 textContent 整替新增 disconnected 派发——spec 正确方向；电池 round-2 NEWIN=0 实证零误伤）。
2. k214 原型四 setter＝plain 世界 anchor/option/output 读写面（trap 世界零可达）。
3. 工厂 OUTPUT own value/defaultValue＋plain 复位臂＝MEl 世界 form reset 交互面（battery round-1 捕获、round-2 收口）。

## 验证

- solo（guard 包裹，每文件单独调用）：round1 `HTMLOptionsCollection.html` **5P/0F**＋`HTMLAnchorElement.html` **1P/0F**＋output value FAIL（工厂遮蔽定谳）；round2 output **2P/0F**＋全 reactions 目录 NEWRED=0·GONE=8 恰簇 A 键·残 24 恒等基线余量；round3（仲裁）form-reset 2P/1F 复现＋`property-reflection-imperative-setup` **2910P/0F/0T**（电池窗 Timeout＝负载伪象，k210 同页先例同数字）；round4 form-reset **3P/0F**＋output **2P/0F**。
- 拼接 shim `node --check` SYNTAX-OK（34 part 顺序拼接 12.3MB）；字节签名 `_k117fSelCollOf`×2＋`_k214MakeTxtSet`×2＋`_zwOutputDefault117`×4 命中。
- `cargo fmt --all -- --check` 零 diff；clippy（guard 包裹 `-p zero-engine --all-targets -D warnings`）rc=0（本轮零 .rs 变更，门冗余留痕）。

## 电池 REG 判读（两轮）

- **round-1**（锚 part03 `76c4d1b8`／part05 `24dc8232`，11.0 min EXIT=2）：GONE=12 中 8 恰簇 A＋4 键落 `declarative-shadow-dom-opt-in.html`（110P→86P 同页截断摆动族，k205/k206 在案 110↔88 摆动同签名＝伪影非刀面收益）；NEWIN=2＝form-reset 真 REG（上节）＋`property-reflection-imperative-setup` 整页 Timeout（solo 仲裁伪象）；gethtml −600 截断族。判读门起效：battery 捕获本刀自身 REG。
- **round-2（终判）**（锚 part03 `3044abe4`／part05 `24dc8232`，9.1 min EXIT=2）：**17770P/318F/10T** vs 基线 17953P/326F/10T＝**GONE=8 恰簇 A 刀面键·NEWIN=0 字节级＝零 REG**·Timeout 10=10 同键恒等；ΔP 页级闭合＝HTMLOptionsCollection +5＋HTMLOutputElement +2＋HTMLAnchorElement +1（刀面 +8）＋gethtml −191（截断 wobble 族，k212 −560／k213 +16 同族摆动）＝**ΔP=−183 算术闭合**。

## census

92,470＋8→**92,478**，距线 **1,615**（s10k214，终版判读锚 part03 `3044abe4699bfb8e`／part05 `24dc8232cce30061`）。

## 挂账

- **A3 跨文档插入升级**：`HTMLOptionElement.html` 1F——setup 面主文档 `createElement('custom-element')` 插 iframe 期望 `['constructed','connected']` got []＝跨文档 CE 构造/连接链（非 A2 范围）。
- **A1 索引 set `_sn > 31` no-op**：真平台 HTMLOptionsCollection 索引 setter 仅前 32 索引可控（ FIXME 精确边界随语料钉面再修）。
- **output value legacy 语义注记**：reactions 判据体按 legacy 语义断言 setter 后 innerHTML 写树（现 spec value 槽语义下 Chromium 不写树）——跟随判据体；`form-reset-callback` 按 spec 语义断言复位回默认层。两页判据共存以 override 捕获闭合。
- 簇 B-E（attributeChanged 非直接路径 ~9F／跨文档三连链 4F／ShadowRoot/Range 3F／with-exceptions 1F）沿承。
