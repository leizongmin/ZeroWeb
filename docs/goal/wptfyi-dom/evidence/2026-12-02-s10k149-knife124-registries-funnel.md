# s10k149 刀124：scoped registries 残面收敛（25F→17F，电池 +8P·REG=0）

日期：2026-12-02（本 clone /home/lei/work/ZeroWeb-3，evidence 目录 gitignored 本地件）

## 目标

上轮挂账：registries 集群电池残面 ~25F（A 腿 /tmp/k123-B-final.log 2350P/25F/0T）。
本刀目标＝探针定谳 → 四族修复 → append 漏斗接线 → 配对电池 REG=0 → census +ΔP。

## 探针定谳（zz-k124-fb / zz-k124-fc，park 至 /tmp/k124-probes-parked/）

- fb（importNode 面）：`document.importNode(tpl.content, {customElementRegistry: scoped})`
  t8i 早退（lit 一参消费面保护）使 options 形跳过真克隆，dst===src 同 handle
  （hdl=__n2 双侧实证）；期望域重钉旧形仅「源 null」重钉，克隆臂重建产物携全局域
  伪影（t6：emptyRegistry 源克隆 reg=global＋proto Global 升级）；DSR 克隆根
  shadowRoot 不在 childNodes 链上走查不达（fd：cer DSR 宿主克隆影内容全局升级）。
- fc（CCF 面）：createContextualFragment 产物快照物化无显式槽落全局域（reg=global），
  frag 字面量缺 ParentNode 查询方法面。
- 文档 getter 面：document proxy get trap `t[prop]` 以 raw target 为 receiver，
  `_zwCeDocGetter` 主文档身份分支恒失配落 default → null（Document-customElementRegistry.html）。

## 修复面（与钉测同提交）

- part06.js 四族：
  - F-A 主文档 getter：trap 内 customElementRegistry accessor 窄面
    `Reflect.get(t, prop, proxy)`（receiver 修正）。
  - F-B importNode：t8i 早退收窄 `typeof deep !== 'object'`（lit 一参形保持视图
    本体；options 形走 R145 真克隆）；走查「dst 公共域 ≠ 期望域即重钉」（源非 null
    → 源域保持；源 null → 'pr' null 印 / 'fb' eff）；src/dst 双侧 shadowRoot 在场
    时 'pr' preserve 配对下行（DSR 影树）。
  - F-C CCF：ctx 域盖章（TEMPLATE → null 域；元素 → resolve）＋scoped 升级走查
    ＋querySelector(All) DFS。
- part05.js（本轮漏斗钩子）：`_appendVariadic` 函数头容器域解析 `_k124Pr`
  （handle/sel → _wrapHandle/_wrapSelector → _zwCeResolveElementRegistry，失败回落
  undefined＝走查旧 `_docEff` 根语义）；展平直子臂 `_zwCeAdoptStampSubtree(kid,
  globalThis.document, _k124Pr)`（frag 展平后为空、尾部走查触达不到直子＝刀②
  _zwCeFragKids 同形漏章教训）；尾部 added 走查（nodeType 1/11）同款第 3 参。
  位置在脚本执行/_ceApplyConn 之前：重钉＋升级先于 connected 派发（spec 顺序）。
  自带 `__zwCeScopedActive`/parse-stamp 门——非 scoped 页零触碰。
- part03.js：`_zwCeAdoptStampSubtree(root, doc, _rootParentReg)` 第 3 参＝根节点
  插入容器的域解析值（spec concept-node-adopt 后代重解析 lookup(parent)）；根调用
  `(root, (_rootParentReg !== undefined) ? _rootParentReg : _docEff, false)`——
  跨文档 adopt 既有臂不传零变化。

## REG candidate 返修（B1 → B2）

B1（根 `_parentReg=_docEff` 无第 3 参）电池翻 REG：
Document-importNode.html「fallback registry for null-registry descendants nested
under non-null-registry ancestors」A 绿 B 红（expected null but got object）。
定谳：solo din 钩子前 20P/0F vs 钩子后 19P/1F→钩子为因（LC_ALL=C awk 提取，
grep 静默零输出陷阱）。根因＝child.append(grandchild)（scoped 容器＋显式 null 子）
同文档插入被按跨文档 adopt 语义（父域＝新文档域）重钉 global。
修＝容器域根父（第 3 参）：scoped 容器下孙保持 null；body（global）下 contents
域 null 印产物重域文档默认＋升级。B2 复跑 REG=0。

## 验证链

- solo（make testharness-web-components FILTER=，bin b7208497cd96d7ec0b7d596b8bcd3606）：
  - din（Document-importNode）：20P/0F（刀122b 15P/5F → 翻 5 面）
  - eih（Element-innerHTML）：11P/1F，仅 iaHTML null（insertAdjacentHTML 解析 ctx
    未用锚元素 registry——与本刀机制同族，挂后续刀）
  - append（scoped-registry-append）：16P/0F（全绿）
  - effglobal：66P/0F；dcr（Document-createElement）：4P/0F
  - 探针页：fb 6P/0F、fc 2P/0F
- 配对电池（corpus-only，探针页 park）：
  - A＝/tmp/k123-B-final.log：2350P/25F/0T
  - B2＝/tmp/k124-B2-battery.log：2358P/17F/0T
  - F∪T comm：only-in-A 8 键＝dcr docdefault＋importNode×5（tpl scoped/global/
    nested/target-registry/preserve-null-ness）＋EIH CCF×2（template ctx＋scoped div）
  - only-in-B2＝空 → REG=0；closure：ΔP=+8＝−ΔF=8 算术闭合
  - EIH 177「innerHTML on a template with a scoped registry」：A 侧 getter 缺陷
    断言两侧恒 null 空转假绿 → B2 真绿（F 集两侧均不含，不进 comm，census 不计）
- 钉测（test-guard 包裹 cargo test -p zero-engine --lib k12）：10 passed 0 failed
  ＝k121 SIH＋k122 家族（b/c/d/e/clone）＋k123 DSR＋k124_registries_face_pins
  8 面（f1 docdefault / f2 scopedopt / f3 globaldefault / f4 nulldomain / f5
  scopedctx / f6 nullsticky / f7 targetreg / f8 parentanchored）
- shim 拼接 node --check：195,049 行 SYNTAX-OK（/tmp/k124-shim-concat.js，
  md5 98bab374a5e904fe1c6a8d455f4cebdf；33 文件序 /tmp/k124-include-order.txt）
- fmt --all --check 过；clippy -p zero-engine --tests -D warnings 过（18.85s，
  f8 编辑后终态复跑）

## 字节锚

- 电池 B 腿 bin：/tmp/k124-arm2.bin md5 b7208497cd96d7ec0b7d596b8bcd3606
- shim 拼接件：md5 98bab374a5e904fe1c6a8d455f4cebdf
- 钉测日志：/tmp/k124-pins.log（PINS-EXIT=0）

## census

刀123 基 82,985P ＋ 本刀电池 ΔP 8 ＝ **82,993P**；距 DC-3 ≥94,093 余 **11,100**。

## 挂账

- insertAdjacentHTML 解析 ctx 未用锚元素 registry（eih 1F，同族机制）。
- registries 余组：createElement upgrade candidate、constructor-reentry、
  criteria/order、initialize custody、Element-customElementRegistry DSR clone
  insert 等面（17F 构成详见下轮 comm）。
- 沿承：fold vs 实测 5,393 口径分裂专项；未上报大池（quirks unitless-length 4.8k、
  dom ~6k、san ~3k、domparsing ~2.2k、domxpath ~1k、webidl 838、xml 252）。
