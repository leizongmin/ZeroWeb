# 刀k237：reference-target 原生 label 关联臂收编（.labels 全域＋setHTMLUnsafe 种子查询/named access 可见性）

- 日期：2026-12-07
- 目标：k236 白名单揭开三页失败面 → label-for 0P/12F → ≥11P、label-descendant 0P/22F → ≥6P、dom-mutation 2P/15F → 全绿；property-reflection 矩阵 `.labels` 子测守绿
- 判读 bin：`d785b31d768110d2745ee7ceb1428fd6`（r7 终版）；链谱 69d04567（diag 基线）→ 0e22855c（r1 stub＋labels 臂）→ efe8fdd6（r2 SR-tree for 臂）→ 60446d97（r3 种子父链重挂）→ 77fc48f4（r4 qS 种子兜底 v1）→ b99f93cc（r5 qS 收窄＋qsa 兜底）→ 67347682（r6 NA 全量触发〔回潮轮〕）→ d785b31d（r7 NA 快路＋DSR 视图 prepend/append＋qsa 去重＋探针钩删除）

## 红相与刀面

三页红相（k236 收编轮 battery 复核钉面）：`.labels` 属性/`for=`/祖先包裹原生 label 关联全缺（k236 hook 只消费 aria-labelledby/ariaLabelledByElements）；dom-mutation 另有 setHTMLUnsafe 种子同 turn 查询/named access 双不可见面。刀面四文件（+430/−58）：

1. `crates/engine/src/js_dom_shim/part03.js`：`.labels` 全域——trap 收集臂（sel/handle 键代理）＋ plain 原型/internals 委托臂，共享核 `_zwK237LabelsOf`（shadow-including 先序走查 `_zwK237WalkShadowIncl`，根域 `_zwK237RootsOf`/`_zwK237ParentHop`〔nodeType 11→host 跳〕，RT 链经 `_k236RtSource`；AccName #225 元素边界空格拼接）；`_zwK237ControlOfLabel` for 臂**严格树域收窄**（round2：父链走查 40 跳找归属 SR，注册表 wrapper 优先＋`_k236EnsureSr` 绑定，light label 回落 `_zwPlainGetById117`——round1 旧形对 document 全域 `[id]` 扫描＝跨 SR 撞 id 假关联，label-for t3 B/E／t12 detached 三翻绿根因）。
2. `crates/engine/src/js_dom_shim/part04.js`：qS/qsa 种子兜底——容器查询引擎空集＋R322 桶零命中时查 `_zwTextElsBySel`（compound 匹配种子顶层＋`_zwHCCollectSubtree` 子树 DFS，plain 代理原样返回不物化；镜像 R54xx 下钻语义）。qS 免 s81 sel 域复验（`_zwIdCurOfSel` 桥读对 plain 节点恒 null＝假阳 violated，round4 探针钉面，live `_matchCompoundOf` id 读已核约束）；qsa identity 去重（r7，`_zwHCCollectSubtree` 含起点本体→顶层命中后 DFS 同元重入，probe12 qsaInput=2 实证）；兜底置于 try 内引擎空集有效点（r5 首版落 post-catch＝qsa 经 s81 归并 return 恒不可达，轮内订正）。
3. `crates/engine/src/js_dom_shim/part05.js`：①`_zwSetHtmlUnsafeImpl` 顶层产物 own parentNode 重挂容器（r3——解析产物出 `_zwFragmentAddedUnsafe` 时 parentNode＝parse 期 body，plain 世界父链整段断＝shadow-including 根走查/isConnected/getRootNode 全断，round2 矩阵 `.labels` 子测 P→F 根因；probe6/7 钉面）；②named access 快路（r7 终形）：种子不入 `_zwPendingAdded` 桶→childList/attr 两 `_zwNARegisterName` 触发面不点火→window 具名属性缺席（dom-mutation 9 子测 ReferenceError，setup_test 局部 const 不外泄、判据体依赖 named access 全局；probe13 f_global=undefined 实证）——快路仅账本操作（缺位安装/本面动态现值直换代＝嵌套批 stale 全局修复），集合形态与异己现值回落 `_zwNARegisterName` 全语义；③`_k236AccText` open-SR 页影回落（`el.shadowRoot` nodeType 11 直取，dom-mutation AccText 门）；④`_zwAttachDeclarativeSRView` own prepend/append（ShadowRoot.prototype ParentNode mixin 路由面对平面对象接收器抛 Illegal invocation，probe13 实证；刀123 只补过 appendChild 同款缺口；语义镜像 `_zwCeViewAppendChild`——childNodes 增员＋parentNode 重链＋连接视图 adopt 盖印走查，prepend 逆序插 0 位保参数树序；字符串转 Text 挂 FIXME 无语料钉面）。r6 回潮轮教训：NA 触发走 `_zwNARegisterName` 全量 collect（含 st69 引擎桥查询）×每子测 setHTMLUnsafe 千级页＝property-reflection 170s→227s 推过页预算整页 Timeout——r7 收窄快路后 137s（快于 r5 基线 170s）。
4. `tests/wpt-runner/src/testharness.rs`：`get_computed_label` stub 首参改直传元素对象（realm 内同一 proxy，identity-exact；SR 内元素 `__zwSelector` 复合形与 setHTMLUnsafe 产物无 selector 两形都不可 document 域解析，selectorFor `#id` 启发式跨树同 id 碰撞锚错节点）；k236 字符串形由 shim 侧元素首参臂回落保留。

## 探针定谳链（13 页）

probe3/4/5（labels 走查面）→ probe6/7（种子父链断钉面：host.p=parse-body、isConnected false）→ probe11（同 turn 查询可见性：doc=true/cont=false 分裂）→ probe12（种子表观测钩：qS 三路命中、qsaInput=2 双计）→ probe13（named access＋SR prepend/append 终局定谳：f_global=undefined／f_gebi=SEED（gEBI R5001 pending 面命中种子本体）／f_seedIc=true／op_prepend/op_append Illegal invocation；r6 复跑 f_global=object＋prepend/append OK）。临时探针钩 `__zwK237SeedProbe` 与 13 探针页判读后全部删除。

## 验证

- solo 终判（r7 bin）：label-for **11P/1F**、label-descendant **6P/16F**、dom-mutation **17P/0F 全绿**、property-reflection **8101P/0F**（137s，快于 diag 语境 170s）。
- 四页 diag↔r7 多重集 comm：GONE 32F＝NEWIN 32P 逐名 1:1（label-for 11＋label-descendant 6＋dom-mutation 15），**零未解释残差**；残 F＝label-for t11 跨 SR move（engine move 语义 gap 挂账 k238 候选）＋label-descendant 16F（setHTMLUnsafe＋未注册 CE TypeError 族，diag 逐名恒等＝基线家族非本刀域）。
- 电池 A/B（arm A 基线 bin `69d04567` 与 diag 字节恒等 / arm B 刀字节 `d785b31d`，串行，01:52–01:10Z 两臂 9.5min/8.5min）：**armA 17874P/256F/8T vs armB 18077P/222F/8T，ΔP +203 构成全解释**——+32＝刀靶三页 F→P 逐名 1:1；+2＝红利页 `declarative-shadow-dom-slot-assignment`（A 侧 `null (reading 'shadowRoot'/'attachInternals')`＝in-doc trap 容器 setHTMLUnsafe 种子查询缺席，恰 k237 qS 兜底刀靶面；页内共享模块级 `div`＝静态 `<div id="div">` named access 容器 vs 局部 createElement 纯 MEl 物化世界——六过二翻分裂面同一机制两世界实证）；+169＝gethtml 截断/挂起点浮动族（**零 Fail 键双侧恒**，arm A P 集为 arm B 真子集，solo 仲裁 A 3423P/B 3143P 反向浮动带 ±280〔battery/solo 四值 3393/3562/3423/3143〕＝既有族挂账非刀效，k233f 同页 −131 同族在案）；T 8→8、F −34＝−32 刀靶−2 红利。**REG=0 字节级**。
- rustfmt `--check` 零 diff；guarded clippy 全 workspace rc=0 零告警；shim 34 part 拼接 `node --check` rc=0；探针页 13 判读后删净。

## 判读域语义沉淀

- setHTMLUnsafe 种子三不可见面：查询面（容器 qS/qsa 引擎窗前恒 miss）、named access 面（`_zwNARegisterName` 触发面不点火）、父链面（parse 期 body parentNode）——三面同源于「种子不入 pending 桶」，修复各自挂账独立刀位。
- NA 快路判据：`hasOwnProperty(backing,name)` 缺位→直装；本面动态现值（`_zwNADynEls` identity 核对）→直换代；集合形态/异己现值→`_zwNARegisterName` 全语义。热路径禁桥（st69 引擎查询×千级 setHTMLUnsafe 页＝页预算 Timeout 回潮）。
- 平面对象 SR 视图方法缺口族：ShadowRoot.prototype 路由面接收器 brand 检查抛 Illegal invocation——DSR 视图方法一律 own 直挂（appendChild 刀123／prepend/append k237 同款）。
- battery 语境 solo 外推禁令再证：reference-target 三页 battery A 侧 0P（F 行在）＝白名单/预算语境差，solo 才是判读域；gethtml ±280 浮动带覆盖 battery Δ169。

## census

+34 → **92,650**（刀靶 32＋红利 2），距 DC-3 ≥94,093 = **1,443**。
