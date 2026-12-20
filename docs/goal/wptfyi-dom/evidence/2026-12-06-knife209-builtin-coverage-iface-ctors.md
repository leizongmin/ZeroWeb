# 刀 k209 判读证据 — builtin-coverage 接口构造器四族修复

日期：2026-12-06 · 语料：testharness-web-components（custom-elements 全目录）· 基线：k208 电池 `/tmp/k208-battery-wc.log`（17733P/415F/11T）

## 目标面

builtin-coverage.html 17F（k208 电池在案）：16 接口 `new klass()` 臂 + canvas 克隆臂 + track `new` 臂。

## 根因四族（5 探针页归因，停车 /tmp/k209-parked/）

1. **多本地名接口 canonical-first-match tag**（15 行：colgroup/h2-h6/ins/pre/q/tfoot/th/thead 等）：`__zwIfaceSuperCreate`（part03.js:11838）以 `__zwHtmlTagIface` 首匹配 tag 建元素（HTMLTableColElement→col、HTMLHeadingElement→h1），而 spec 元素接口构造步要求 localName = new.target 注册定义的 local name（options.extends）。`_ce_byCtor` ctor→name + `_ce_registry[name].localName`（customized built-in 非空，autonomous null）反查修复（part03 `_k209Tag` 臂）。
2. **canvas 克隆无 CE 重升级**（2 行）：standalone canvas（`_zwMakeCanvas`）own cloneNode（R128 块，part05.js:14062）复制 is 内容属性但不按 is 重升级 → `cloneNode().constructor !== klass`。修复＝属性复制章后 `__zwCERegistryLookup(is, 'canvas')` 双门命中挂定义 ctor.prototype（part05 `_k209CvDef` 臂）。
3. **track Illegal constructor stub**（1 行）：part01b.js:55 stub 使 `class extends HTMLTrackElement` super() 恒 TypeError。part03 track 分支（刀113 原型换链）增媒体包装同款 WC-M1 收口（part03 `_k209TrWrapped`）：new.target 已注册（getName 命中）→ tag 反查 → `__zwIfaceSuperCreate` 建面；升级在途消费 `_zwCeExisting`；直构造/未注册子类落回原 stub（audio_constructor 同判据）。k152 常量章：包装 .prototype 指换链后原型（常量已随迁），ctor 自身常量经 setPrototypeOf(包装, 原stub) 链可达。
4. **form/script 占位早于接口循环**（收编自 solo 复验 2 残红）：R3019（part03.js:1833）/s93（:1841）占位使 `!globalThis[...]` 恒假、stub 永不安装、HTMLFormElement 且不在 `_zwHtmlElementIfaces` 列表。占位处就地包装（part03 `_k209FsWrapped`/`_k209ScWrapped`），语义同 3；script.supports 静态随 globalThis 引用置换后挂包装（k161 块顺序不变）。

## 验证

- 34 部拼接（22 文件声明序）`node --check` OK；终版 bin `4f35a475195afa08cd6a3357b558b0e1`（test-guard 显式 `cargo build --release --bin zero-wpt-runner`），刀体特征串 bin 内 grep 断言 `_k209Tag/_k209TrWrapped/_k209FsWrapped/_k209ScWrapped/_k209CvDef` 全命中。
- solo builtin-coverage：**427P/17F → 444P/0F**（终版 bin）。
- 邻页 solo 对基线行恒等（零 REG 预筛）：HTMLElement-constructor-customized-builtins 2F≡、Document-createElement-customized-builtins 0F≡、pseudo-class-defined 15F≡、HTMLElement-constructor 8F≡、CustomElementRegistry-getName 2F≡。
- 电池（发射门：bin md5 断言 + 特征串断言 + PROBE-NOT-PARKED，/tmp/k209-battery.sh，setsid+flock 脱离，00:23:20–00:31:31 无争抢窗）：**18427P/398F/10T**。
- F∪T multiset comm（前缀剥除）：**GONE=18**＝17 builtin-coverage 行恰刀面键 + prop-reflection-idl-setters 整页 Timeout（k208 争抢尾伪影页本窗完跑，k208 四证在案）；**NEWIN=0 ＝ REG=0**。
- ΔP +694 算术闭合：gethtml.html +651（截断漂移噪声族，F/T 两侧恒等 Timeout 行双在案）+ property-reflection-idl-setters +26（完跑解锁）+ builtin-coverage +17（恰刀面）。T 11→10 = 恰 prop-reflection 完跑。零未解释项。
- census：92,381 + 17 = **92,398P，距 DC-3 校准线 ≥94,093 余 1,695**。

## 挂账

- `:defined` 家族（~40F）：宿主匹配器 `PseudoClass::Defined`（crates/dom/src/query.rs:637）缺 SVG 命名空间豁免（SVG-ns 恒 defined）；iframe 文档 getComputedStyle 结构性缺口（iframe-doc 元素 gCS 返回 ''、`doc.styleSheets` 未定义于子文档字面量）≈29F 中大刀位，涉样式系统邻域协作。
- per-realm registry 的 new.target 定义反查未覆盖（本刀仅主 registry；scoped/子 realm `new klass()` 定义仍走 canonical tag）。
- `:state()` 函数伪类族 11F 沿承。
- 本轮零 .rs 变更＝fmt/clippy 门不适用（k208 先例）。
