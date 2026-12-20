# 刀k213 · custom-elements/reactions 表格家族 13F 收编（HTMLTableElement 10＋TableSectionElement 2＋TableRowElement 1）

日期：2026-12-06 · 语料 pin `31597693` · 执行席 solo 收刀

## 刀面

- `custom-elements/reactions/HTMLTableElement.html` 10F：caption setter×2／deleteCaption／tHead setter×2／deleteTHead／tFoot setter×2／deleteTFoot／deleteRow(0)。
- `custom-elements/reactions/HTMLTableSectionElement.html` 2F：deleteRow() on thead／tfoot。
- `custom-elements/reactions/HTMLTableRowElement.html` 1F：deleteCell()。

## 根因分解（三层链）

- **L1 表格写侧泛化 stub（part17 k122）**：M-world（iframe contentDocument）表格元素的 deleteCaption/deleteTHead/deleteTFoot/deleteRow/deleteCell 落 brand+arity+返回 undefined 的泛化 no-op stub；caption/tHead/tFoot setter 为 expando own 槽 set——遮蔽原型 getter，值不入树。probe 实证：`capSet=(identical)`（setter 后 getter 回读同一对象）而 `innerHTML` 树为空。
- **L2 insertBefore 尾臂连接派发恒 miss（part03）**：`_zwMElInsertBefore` 尾部 CE 连接派发臂仍是旧 nodeType 9 祖先 walk——在 iframe 双树 plain 视图恒 miss（body 视图链止于合成 body 字面量、无 Document 节点）；appendChild 臂刀117f 已换 `_k117fPlainConnected`，insertBefore 未同步。
- **L3 深层解析子无 ownerDocument（part05 R365）**：innerHTML 解析产物只有顶层 kid 被 R365 盖章，深层（tr>td>CE）无 ownerDocument → 插入 walk 的 k117f entry 反查（按 `node.ownerDocument ≠ globalThis.document`）对深层 CE 恒 miss。

## 三面实现

- **Face 1 真 setter/op（part03 k192 IIFE）**：`_k192Def` 扩第 4 参 `set`（SetFunctionName `'set <name>'`）；`_k192SetTblMember(prop)`：null→移除首个匹配；caption 非 caption 形 TypeError、section 家族非 section 形 TypeError；localName 不符 HierarchyRequestError；祖先链身份比较 walk→HierarchyRequestError；caption 移旧＋`insertBefore(value, firstChild)`；thead/tfoot `_have>=0` 捕后继引用→移旧→插回，thead 无既有时插首个 tbody/tfoot 前、tfoot append。`_k192DelTblMember(tag)`（按 localName 找首个匹配 remove）＋`_k192DeleteIdx(listGet)`（`Number` 归一、NaN→0、`index < -1 || >= length` → IndexSizeError、-1 末位、victim.remove()）。安装 deleteCaption/deleteTHead/deleteTFoot＋`_k192Tbl.deleteRow = _k192Sec.deleteRow`（rowList）＋`_k192Row.deleteCell`（cellList），独立 try 块。part17 k192-block stub set 分支既有 `if (!d || typeof d.set === 'function') return;` 自动让位——trap 世界零可达（proxy get/set trap 优先供给同名 IDL）。
- **Face 2 ctxTag 解析（part03 `_zwInnerHTMLSet`＋part05 R181 setter 对偶）**：`_zwMBuildBodyTree(html, '', undefined, undefined, _zwMElCtxTag(node))`——新增 `_zwMElCtxTag`（table/thead/tbody/tfoot/tr/td/th 返回 localName 否则 ''）；ctxTag 直传原始串走深臂（`_p5SubtreeFn(ctxTag ? innerHtml : html, 'body', …)`，s10k60 形），以表格上下文包裹解析，绕开 in-body 起始令牌忽略规则（caption/col/colgroup/tbody/td/tfoot/th/tr 在 in-body 整体忽略＝body 包裹丢行组）。判据 4/7 `thead.innerHTML='<tr><td>…</td></tr>'` 回读恒等由此成立。
- **Face 3 深层构造与域（part05 R365 setter）**：T-od——顶层 kid 循环内新增 `_k213od` 递归 ownerDocument 盖章（每层闭包捕获 `_r365EffDoc`）；T-up——顶层循环后整子树升级 walk：tagName 含 `-` 时 `_r365Reg.get(tag)` 直查＋`_ceRunCtor`（P13 `_ceUpgraded` 一次性门吸收重复；detached `_r365Reg` null → 整臂跳过零变化）。

## 关键诊断（探针拆臂法）

- **`_ceUpgradeSubtree` 非参数化陷阱**：scoped-resolve 门 `_zwCeResolveElementRegistry(el) !== globalThis.customElements → return` 把 doc-default registry 定义的 CE 候选误弃——solo round2 `takeLog ['constructed'] got []` 用它修不动；改 `_r365Reg.get` 直查＋`_ceRunCtor` 后构造修绿。
- **solo round2 残 2F（tHead/tFoot connected）**：T-ctx 后 CE 落深层（tr>td>CE），R365 只升顶层 kid → parse 不构造；T-up 递归 walk 修绿。
- **solo round3 残 2F（`takeLog ['connected'] got []`）**：插入 walk 对深层 CE 不派发。排除 `_ceRunCtorInner` 记账假说（grep 实证不碰 `_ceConn`）；probe round6 拆臂 G/M/N/I/O/P 双层对照——顶层 CE 臂绿、深层臂空、CE 无 ownerDocument → T-od 递归盖章后 10P/0F。
- **probe round4 C/D/E 臂 log= 空**：Face 1 树插入成功（`thead.innerHTML` 回读恒等）但 connected 不派 → L2 定位 → insertBefore 尾臂镜像刀117f（`_k117fPlainConnected(node)`＋`_k30Doc !== globalThis.document` 门→`_ceApplyConn(c, true, _k30Doc)`）后全臂绿。
- **探针臂设计坑**：`document.customElements` 主文档 undefined（须 iframe 语境）；thead 不能直挂 body；grep pattern `probe [GMNOP]` 漏 I 臂（未取不影响定谳）。

## REG 风险面清单

1. insertBefore 尾臂换判＝全部 plain insertBefore 非主文档树新增 connected 派发（spec 正确方向；reactions Range/Selection/ParentNode/ChildNode 预筛已过）。
2. part05 innerHTML setter 三改（ctxTag／T-up 构造／T-od 盖章）＝iframe/detached factory parse 面（node-realm/adoption 族）。
3. k192 原型 delete/set 新增＝detached doc 表格操作面。

## 验证

- solo（guard 包裹，每文件单独调用）：`HTMLTableElement.html` **10P/0F**（round1 0P/10F → round4 10P/0F）；`HTMLTableSectionElement.html` **2P/0F**；`HTMLTableRowElement.html` **1P/0F**——13F 恰刀面全收。k212 面核验：`Document.html` **12P/0F**＋`HTMLTitleElement.html` **1P/0F** 持绿。
- reactions 目录其余 26 页 solo 预筛：Fail 全行键对 k212 电池基线 join＝**comm -23 空**（32 个 solo F 全部既有红键，零新增）＋**comm -13 恰 13 刀面键**（基线 reactions 45F＝13 刀面＋32 其余，算术闭合）＝无巨幅 REG 签名。
- `cargo fmt --all -- --check`：零 diff。clippy（guard 包裹 `-p zero-engine --all-targets -D warnings`）：rc=0。
- 电池 REG 判读：见下节。

## 电池 REG 判读

基线 `/tmp/k212-b3-full.txt`（k212 收账后 **17924P/349F∪T**）。终判电池 `/tmp/k213-battery.log`（发射锚 md5：part03 `1d608374…`／part05 `a3cd1d8e…`，pid 1042274，TIME_LIMIT=2400，8.7 min 完跑 EXIT=2 含 F 常态）。

- **F∪T multiset comm**（LC_ALL=C awk 提取＋全行键 comm）：**17953P/336F∪T vs 17924P/349F∪T**（326 Fail＋10 Timeout）＝**GONE=13 恰刀面**（HTMLTableElement 10＋TableSection 2＋TableRow 1）、**NEWIN=0 字节级＝零 REG**。
- **Timeout tally**：10=10 同键恒等（T-IDENTICAL）＝F 集对整页挂起盲区已覆盖。
- **ΔP 页级闭合**（全电池仅 4 页漂移）：HTMLTableElement +10＋TableSection +2＋TableRow +1（刀面）＋gethtml +16（兄弟流负载截断 wobble 族——k212 轮该页 −560、本轮 +16 回弹，在案噪声族）＝**ΔP=+29 算术闭合**。
- 终判：**零 REG，13F 全收编**。

## 提交字节构成核验（判读域→入库域对账）

- 提交 `9cbd80bd8` 的 part03 blob md5 `60fdca2a…` ≠ 电池锚 `1d608374…`——差异经 release bin 内嵌 shim 跨度抽取（include_str! 逐字嵌入，bin mtime 05:37＝判读构建）定谳：**bin 内 part03 md5＝电池锚恒等**，现文件差量恰为**刀k197 两个 hunk**（iAH `__zwViewSel` 镜像＋`:dir` plain 臂，兄弟流提交 `b8a30bfaf` 经 autostash pull 并入工作树后随本刀同批入库）。
- 结构三证：`b8a30bfaf ∈ ancestors(9cbd80bd8)`＝k197 在祖先（非树快照覆写）；`9cbd80bd8` 自身 diff part03/part05 **k197 行数=0**＝纯 k213 hunk；bin 跨度 vs 提交内容 diff 仅 k197 添加＝**k213 hunk 字节恒等**（判读 hunk 与入库 hunk 同一字节）。k213×k197 交互面自守卫（k197 臂 `__zwViewSel` 槽空即跳过＝innerHTML plain 产物零触达）。
- 合并字节收敛核验（重建 bin＝提交字节）：reactions/HTMLTable 三页 **13P/0F**＋reactions/Document **12P/0F**，刀面与 k212 面在合并域持绿。

## census

92,457 ＋ 13（表格家族 13F）→ **92,470**，距 DC-3 线 ≥94,093 差 **1,623**。

## 挂账

- 判读纪律教训（已落 memory）：wpt-runner 电池模式**收尾统一打印**（`run_web_components_cases` 全页跑完才 println）——运行中零 Pass/Fail 行＋100% CPU＋RSS 增长＝健康在飞；本轮误读为页 1 卡死连杀两轮健康电池后由 `cmd_testharness_web_components` 源码定谳，第 3 轮放跑完 8.7 min 恰为正常时长。杀链禁用陈旧 pid 清单（重发后旧 pid 全作废）。
- T-up walk 无界性属潜在风险（ctor 内 createElementNS/createElement 追加同标签链理论上无界下潜）——语料 362 页电池零暴露，prefix-timing 3F 前存红恒等；不扩范围，留待 fuzz/语料新钉页驱动。
