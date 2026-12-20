# VERDICT — 刀k396（dup-html-body 4F 簇）

日期：2026-12-15 ｜ 席位：k396（本席）｜ 判读 bin：`12037baa3f74db127193ad8a25ebc7a1`（组合态：本刀 part13 + 兄弟席 k397 part05 `__zwCerDisc` WIP——bin strings grep 双符号 12/2 内嵌实证）｜ HEAD 快照：5bf8596f7（发射时）＋status_dirty=2（part05 兄弟 WIP + part13 本刀）

## 根因链（probe 定谳）

sanitizer-duplicate-html-body 4F 全形＝`assert_subtree_equals` 从 documentElement 起整树 `isEqualNode`（Path 报 `[object Document] / <HTML>`＝整树有差异不定位层）。zz-k396 探针矩阵定谳：

1. **nosan 对照**（D-nosan-dup-body/html-body）：`<body><body data-bad data-good>` 与 `<html><body><html data-x><body data-y>` 纯解析 dup-merge 属性合并**正确**（html5ever spec in-body dup body/html start-tag merge 语义在位）——解析器层零缺陷。
2. **消毒层缺陷＝part13 `_zwSanFilterElementAttrs` data-\* 臂方向矩阵**：
   - data-\* 臂在属性过滤最前 `continue` 短路，keep 判定的放行印记只认「raw 无属性方向（`__zwNoAttrDirection`）＋显式 `dataAttributes:true`（`__zwDataAttrExplicitTrue`）＋allowlist 命中（`_daHit`）」三条件——**canon 印记只认顶层 raw.attributes/removeAttributes**（`cfg.__zwNoAttrDirection = !hasAttrs && !hasRemoveAttrs`，part13:361），per-element 条目的 attributes/removeAttributes 不进印记；
   - removeAttributes（全局或 per-element）对 data-\* 属性**零生效**（短路臂 never 走到第 5 臂 hitGRem/hitERem）——duplicate-html-body unsafe tc0/1/2（removeAttributes:["data-bad"×族] 期望剥 bad 保 good）全 F 的直接根因；
   - safe＋per-element attributes 在席时 data-\* 仍缺省放行（`__zwNoAttrDirection` 对「顶层无键」恒 true）——tc5（elements 条目 attributes:["class"] 期望 data-foo 剥）F 根因。
3. **非缺陷排除**：纯 dict elements 数组形（elements:[{name:body,…}] 无 html 条目）产物 html 无子＝「html 不在 allowlist→移除→空文档」spec 自洽形（k14 语义在册、parseHTML 语料同形 Pass）——zz 探针 M-dict ACTUAL 空非缺陷。
4. **parseHTMLUnsafe 全文档臂产物 docEl 缺 outerHTML/innerHTML getter**（k389 嫁接面序列化描述符未挂——探针 docEl-oh STEP=undefined 实证）：本刀语料域不消费（isEqualNode 走 NodeIterator 不走序列化），记账挂账不扩面。

## 刀面

`crates/engine/src/js_dom_shim/part13-sanitizer.js` `_zwSanFilterElementAttrs` data-\* 臂方向矩阵重写（唯一改动文件）：

- `_rmG`/`_rmE`＝全局 cfg.removeAttributes / per-element elEntry.removeAttributes 非空（canon 缺省补写 [] 与显式空数组同形，故按 length>0 判显式）；`_rmDir=_rmG||_rmE`；`_rmHit`＝双名单 `_zwSanListHas`（`_zwSanSameAttr` exact）。
- `_alDir`＝cfg.attributes !== undefined || elEntry.attributes !== undefined（canon 不变量：两键仅 raw 显式时存在——OPTIMIZATION 注释记理由）。
- 方向矩阵：`_rmDir`→`_daKeep = !_rmHit && 回落判定`（命中剥 safe/unsafe 同＝叠加剥除方向压过缺省布尔；不命中回落原放行）；`_alDir`→safe `ExplicitTrue || _daHit`（unsafe 维持 `dataAttributes !== false || _daHit`——parseHTML unsafe 段 {attributes:["id"]} 期望 data-xyz 保留实证）；无显式方向→原三条件（unsafe：canon 布尔）。
- 旧条件尾部 `|| _daHit` 在无显式方向分支恒 false（`_zwSanAttrAllowHit(undefined|缺省条目)` 不含 data-\* 命中面）删去等价。

## 判读（A 臂＝k395 committed san log 3352P/39F/T6）

电池 02:26:22→02:43:49 三腿串行（san 6m16s／dp 2m49s／tt 8m22s，兄弟席停手让位＝单席无争抢窗）。bin `12037baa`（组合态：本刀 part13＋兄弟席 k397 part05 `__zwCerDisc` WIP——bin strings grep `__zwCerDisc`×12＋`_rmDir`×2 双符号内嵌实证；launch 三件核 echo＝盘上 md5 恒等、HEAD 5bf8596f7、status_dirty=2 双 WIP）。

- **san：3356P/35F/T6（真实域，剔双 zz 探针页 29 Fail 后）＝GONE-F=4 恰 sanitizer-duplicate-html-body 4 脸全簇、真实域 NEW-F=0、ΔP +4 算术闭合零残差**（3352＋4＝dup 4 脸 Fail→Pass 转化；页级 F 运动仅 dup 4→X 一行）；T 页集 6=6 逐页恒等（trustedtypes-report-only／xml-doc-report-only／unvetted-report-only／a-navigation?target=html|svg|mathml＝在册负载窗双峰族）。
- **dp：3296P/171F/2T 与 A 臂全同＋cmp IDENTICAL（逐字节恒等）＝回归域零漂移**。
- **tt：2963P/19F 与 A 臂全同＋cmp IDENTICAL（逐字节恒等）；行首锚 T=16、宽松 'Timeout' 计数 71=71（k395 VERDICT 口径瑕疵承——judge 脚本宽计数，双臂同口径恒等）**。
- zz sweep：29 Fail＋2 ZWRT-PAGE＝31 行全探针（zz-k396-dup 23＝assert_unreached 恒 F dump 案；zz-k397-cer-probe 6＝兄弟席探针案）——剔除记账不重跑，判读域 49 页集恒等。

**计分 sanitizer-api +4（dup-html-body 4F 出清）。**

## solo 验证链

- r1（bin ab370a92，`_rmDir` 声明笔误）：`_rmDir is not defined` ×2 脸假红——声明补后弃。
- r2（bin 849851670）：dup 12P/0F 翻绿＋parseHTML 49P/0F 恢复，但 basic-filtering 6F＋boolean-defaults 1F 翻红（safe `_alDir` 分支丢 `__zwDataAttrExplicitTrue` 短路——dataAttributes/0 {attributes:[],dataAttributes:true} 期望 data-x/y/z 全保实证）——恢复短路后弃。
- r3（bin 12037baa）：dup 12P/0F＋boolean-defaults 3P/0F＋basic-filtering 354P/0F＋parseHTML 49P/0F＋modifiers 22P＋custom-elements-is 32P＋removeUnsafe 8P＋config 72P＋get 9P＋noahs-ark 22P 全绿；declarative-shadow-root 13P/2F＝挂账基线同脸持平（非新红）。base-immutable 页电池域外（skip 滤外 0/0＝k395 基线同态）。

## 语料审计（回归风险闭合）

- removeAttributes 名单含 data-\* 的页：base-immutable（data-drop 仅 get() 断言不入运行时）、duplicate-html-body（本刀目标）——零冲突。
- safe＋显式 attributes＋data-\* 期望保留的脸：boolean-defaults dataAttributes/0-3（ExplicitTrue 短路承接）——r2→r3 修复闭环。
- unsafe＋显式 attributes＋data-\*：parseHTML unsafe 段 {attributes:["id"]} data-xyz 保留——unsafe 面维持缺省布尔承接。

## 记账

- zz-k396-dup＋zz-k397-cer-probe 双探针页留置语料（兄弟在飞工件不触碰），判读剔除记账；基线页集 49，B 臂 51−2 zz＝49 对账。
- 兄弟席 k397（part05 `__zwCerDisc` CE-reactions 域）组合态同窗：若 GONE-F 多出 custom-element-reactions 脸＝k397 刀面效应，归因分账防双计（NOTICE 已记）。
