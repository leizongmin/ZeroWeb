# 刀123（s10k148）收账：DSR 转登深克隆＋克隆件 DECL_NULL 盖印＋cer-less 克隆根文档默认章＝registries 集群 37F→25F＝电池 +12P·REG=0

**日期**：2026-12-02。**刀域**：D3 connect/append ≈12F（scoped-registry-append.html 9F＋CustomElementRegistry-upgrade.html 3F，s10k145 三家族切分承续）。**刀面**：part05.js＋part03.js＋part04.js（trace 全清终版）＋新钉 part213 4 面＋part212 e4 面订正（测试文件）。

## 三修复面

**① transfer 深克隆（face 242 幻影传染根因）**：`_zwTransferDeclarativeSR` 旧 `.slice()` 只拷数组壳——克隆体 shadow registry 与源 `__zwDeclarativeSR` 回声视图共享 kid 包装对象（seq 探针 face B `bXf===face A aSx` 同一 JS 对象实证）→ face A 经克隆 shadow appendChild 直接改写源 template contents → face B 转登再共享同一包装＝幻影子跨 face 传染（append.html face 242 整页 1F）。修复＝逐棵 `_zwDeepCloneEl(_tdK, true)`＋`_zwK91Set(_tdCc,'parentNode',_wrapHandle(rootHandle))` 反链新根 wrap。克隆载体双形（transfer＝模板 contents 克隆／VIEW＝`_zwCloneDeclarativeSRView` 宿主克隆）共享隔离语义。

**② 克隆件 DECL_NULL 盖印（null 域语义保持）**：源视图根 `_zwCERegistry` 为 declarative null 印（`_zwCeIsRegNullMark` 判）时，无槽克隆件递归盖 `_ZW_CE_DECL_NULL_REG`（`_tdStampWalk123`：nodeType===1、`_zwCeElRegSlots.get` undefined 时 set、childNodes 递归）。不盖印则 adopt walk/链读把克隆件落文档默认（f242d face A `expected null but got object` 根因）；DECL_NULL 粘滞使 adopt walk sticky skip（`_k123DeclSticky`，wRst 臂）＝append 16/0 remain-null 面。seq10 实证源包装本无槽位（「槽位随克隆继承」注释为空真），盖印是克隆件唯一槽来源。

**③ cer-less 克隆根宿主文档默认盖章（initialize no-op 门显式槽可见）**：`_zwConsumeCloneEchoSR`（CCE echo 消费臂）绕过 `_attachShadow` 直建注册，缺刀④缺席默认章 → 克隆根 own 槽 undef → initialize 根非 null 短路门（part03 SR 臂只读 own 槽，e5 订正刻意无 docDefault 回落）读不到显式槽 → scoped initialize 误盖整树（CustomElementRegistry-initialize 12P/1F 回归根因；A5 基线经 R5433 命令式臂 `_attachShadow` 刀④获得同语义）。修复＝CCE else-if 臂 `_zwCeDocDefault(宿主 ownerDocument)` 盖章。transfer 臂（模板 contents 克隆）不盖章：面向跨文档 adopt，预盖主文档默认会钉死 adopt 重解析（f242seq face B）。

## 曾试形证伪（qSA 补章＋SR 级 adopt 域旗标，已整体移除）

scoped SR adopt 时对 unset 后代 qSA 补章 `_docEff`（＋resolver 读臂＋transfer 拷贝臂的 `_zwCeAdoptDocEff123` 旗标机制）＝毒化 scoped shadow 内 unset 候选（define-upgrade-criteria/order 簇 +3F 回归）。四步二分定位（CCE 章／transfer 深克隆／wUns／qSA 各臂独立 toggle）定谳 qSA 臂单独翻红；移除后 13/1＋5/2＝A5 水平且 append 仍 16/0＝非必需，整块移除＋旗标机制删除。

## k122e e4 钉面订正（本刀发现，测试文件不改 shim）

旁邻钉测家族复跑暴露 `k122e_initialize_clone_transport_pins` e4 翻红（`n1=false`）。定谳：k122e 旧判据 `n1===r4` 是 resolver 宿主链爬升泄漏形（SR 臂越 SR 边界读到 h4 槽）——**living standard initialize 步 4 只遍历 inclusive descendants（不进影子树）**；cer-less SR 缺席默认＝宿主 node document registry（CustomElementRegistry-upgrade.html face 4 上游实证：scoped 树内 cer-less DSR 读全局＝宿主文档域非宿主槽链，该 face 正是本刀 A-only 三 upgrade 行之一）；no-BC Document 未关联＝null（scoped-registry-initialize face 1）。e4 形状（imperative attachShadow 于 `new Document()`，initialize 宿主）上游真值＝sr4/n1/nsr/n2 全 null、h4 与浅树后代＝r4——新面加 `lk4` 浅树后代臂保「浅树盖印 YES／影子不下行 NO」双判据。spec 原文：`The initialize(root) method steps are: ... For each inclusive descendant inclusiveDescendant of root, in tree order: ...`（/multipage/custom-elements.html）。订正只动 part212 测试文件，shim 字节零变化。

## 电池（registries 集群 corpus-only 配对，探针页 park 后不入发射）

A（k122e-arm5 基线）**2338P/37F/0T**（与 B6 记录恒等）→ B（刀123 终版 trace-free）**2350P/25F/0T**：ΔP+12/ΔF−12 算术闭合；F 集 comm A-only 12 行＝append×9＋upgrade×3＝本刀修复、B-only 0 行＝**REG=0**；T 双臂恒 0。solo 口径：append 16/0、upgrade 5/0、initialize 13/0、EG 66/0、SR-init 3/0＋12/0（全部 =/优于 A5）。挂账持平：scoped-registry-initialize 36/3、initialize-upgrades 10/2。探针页（zz-k123-* 18 页）按刀①协议 park 至 /tmp/k123-probes-parked/ 后重跑目录级终判。

## 钉测与负对照

新钉 part213 `k123_dsr_clone_transfer_pins` 4 面全绿：f1 isolated（克隆隔离＋源零污染）、f2 nulldomain（克隆件读 null＋显式 null 保持）、f3 docdefault（cer-less 克隆根 registry=window.customElements＋scoped initialize no-op）、f4 cerstaysnull（cer 克隆根 null 粘滞对照）。负对照双臂：①VIEW 盖印停用仍绿＝盖印桥内不可观测（body 级克隆走 R5433，链读经 SR 槽即 null）——粘滞 adopt 可观测面由语料常驻承载（append 16/0），钉测注释文档化；②CCE 章停用 f3 翻红（`f3:BAD:pre=true,post=false,ab=false`）＝f3 承载性确认，恢复后复绿。k12 家族 9/9 全绿（k122×5＋k123＋k120/121/knife12；含订正后 k122e e4）。

## 质量门与字节对账

rustfmt 净（part213/part212 已格式化；computed_style.rs 漂移为 HEAD 既有非本刀域，s10k60 fmt 既有漂移挂账不变）；clippy `-p zero-engine --tests -D warnings` 干净。字节对账：part04/05 相对 `/tmp/k123-good-traces`（验证态快照）**零新增行**（纯 trace/旗标行删除），part03 仅 1 行新增（S.initR else 恢复 HEAD 形）——负对照 toggle（CCE 章 stop→restore）字节精确，当前树 ≡ B-final 语料验证态（2350P/25F/0T），无需语料复跑。拼接校验按 js_dom_bridge.rs include 全序（part01b 在 crypto 字面量内部，漏拼＝SyntaxError）。

## census

82,973（刀122e 权威）+12＝**82,985P，距 DC-3 校准线 ≥94,093＝11,108**。

## 挂账（沿承不动）

scoped-registry-initialize 余 3F／initialize-upgrades 余 2F（tree-order fragment-view getter 缺口＋declarative initialize-before-define custody）／Element-innerHTML 余 3F／importNode solo 5F／prefix-timing 3F／cbi-via-NS 2F／docns 1F／per-document 1F／attribute 1F／constructor-reentry 2F／Construct 1F／criteria「other frame trees」1F／order 2F；attachShadow 域 SR wrapper live accessor 印章写静默丢（无语料断言面）；fmt 既有漂移 15 区 sweep 专刀。
