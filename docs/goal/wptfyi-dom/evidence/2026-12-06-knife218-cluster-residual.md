# 刀k218：custom-elements/reactions 簇残池 5F 收编（NamedNodeMap 3F＋with-exceptions 1F＋HTMLOptionElement 1F）

日期：2026-12-06。基线：k217 推送后 origin/main `61713c5a0`，census 92,498（距 DC-3 线 94,093 差 1,595），电池基线 k217 round-2＝18304P/301F/10T（F∪T 全行去重 311 键）。

## 探针归因（zz-k218-residual/diag/probe2/probe3，solo 判读后电池前删净）

| 面 | corpus 页 | 修复前行为 | 根因 |
|---|---|---|---|
| N removeNamedItem(NS) | NamedNodeMap.html testAttributeRemover ×3 | `getAttributeNode(ns)` miss → NotFoundError | `_nnmProxy` removeNamedItem/removeNamedItemNS 共享臂把 `(a,b)` 两参 `String(a)` 单参折叠——removeNamedItemNS(namespaceURI, localName) 落 `getAttributeNode(String(ns))` 单参查询恒 miss |
| W with-exceptions | with-exceptions.html 多参 `before('', docEl)` | 未捕获 Illegal invocation（转换期摘 docEl 后应再抛 HierarchyRequestError，reaction 先于 throw） | M-world CharacterData 无 before/after/replaceWith 自备供给 → Element.prototype 路由 own 缺席 |
| A3 跨文档插入 | HTMLOptionElement.html | connected 缺席（text setter 后甚至 got `[]` 全零派发） | `_ceApplyConn` ns/nh 分支 per-realm 反查被第 5 参 `_k200Synthetic` 门锁死 → entry 恒 miss 零派发 |

## 刀面字节（part03.js 单文件五处，diff +234/−10）

1. **Face N**（`_nnmProxy` ~41139）：removeNamedItem/removeNamedItemNS 拆臂——NS 形 `getAttributeNodeNS(a==null?null:String(a), String(b))`、plain 形 `getAttributeNode(String(a))`；miss 抛 DOMException NotFoundError；命中走 `_zwRemoveAttributeNodeCore`。
2. **Face W**（`_zwAttachCharacterDataMethods` ~33836，splitText 块后）：`_k218Has`（host-including inclusive ancestor 递归 walk，depth>128 剪枝）、`_k218Detach`（`par.removeChild` 主路＋手工 splice 回落＋`_ceApplyConn(x,false,hintDoc)` 摘除补偿——doc 面零派发补派、element 面已派由刀㊱双键 was 记账门吸收）、`_k218Conv`（nodeType!=null 对象直入；否则 od.createTextNode；单参返裸节点无摘除、多参 fragment 逐参 Detach+appendChild）、`_k218ViablePrev/Next`（sibling 链 identity 走查 4096 帧卫）＋ `n.before/after/replaceWith` spec 直译（viable sibling 按参数表 identity 排除、非跳过 Text/Comment；pre-insert validity 在摘除后插入前；replaceWith childrenToExclude=«this»、`node===n` 直插）。FIXME：单参 doc 级旧父摘除零派发不扩面。注释引 DOM §4.2.8 ChildNode / concept-node-convert / pre-insert validity。
3. **Face A3 hook**（`_zwMEl` append/insertBefore 尾，29507/29661 两站）：`_k30Conn && _k30Doc && _k30Doc !== globalThis.document` 域门传第 5 参 `_k200Synthetic` 放行 per-realm 反查——纯 shim 合成树操作无解析器升级站可抢跑、主文档形自排除、k212 域一致门自含。
4. **adopted 双章门**（`_ceApplyConn` walk 体）：`_k218WasUp = _ceUpgraded.get(node)===true` **升级块前**取样（A3 形同分支升级先跑，事后读恒真）＋两 per-realm 反查臂置 `_k218Realm`；adopted 派发门 `_wcOldDoc !== _wcNewDoc && !(_k218Realm && !_k218WasUp)`。
5. **k214 臂 hint**（`_zwTextContentSet` ~31060）：旧子断连 `_ceApplyConn` 传 `node.ownerDocument` hintDoc＋synthetic 旗——per-realm 域门 entry 反查连通；主文档形自跳过零变化。

## solo 三犯三修闭环（REG 全部电池前捕获修复）

1. 首刀 A3 多派 adopted：got `["constructed","adopted","connected"]`——`_k102` adopt 盖印不喂 handle 元素 ownerDocument getter → `_wcOldDoc` 回落读主文档 ≠ hint 新文档 → 加 `_k218Realm` 章。
2. 二刀断连零派发：text setter 后 got `[]`——k214 臂无 hintDoc → per-realm 域门 entry miss → k214 臂补 hint＋synthetic 旗。
3. 三犯 adoptNode 误杀：Document.html expected `['adopted']` got `[]`——该形 createElement 时已在 per-realm 工厂升级（constructed 在案）adopted 必须派 → `_k218WasUp` 升级块前取样＋门改 `!(_k218Realm && !_k218WasUp)`；修复后 Document 12P/0F。

## 验证链

34 part 拼接 `/tmp/k218-concat2.js`（209,681 行）`node --check` PASS → 显式 `cargo build --release --bin zero-wpt-runner` → bin md5 `ec28ddb957cc252a98a0d6168d69fef7`（launcher 内嵌 exec 前断言）→ 三靶页 solo 全绿：NamedNodeMap 14P/0F、with-exceptions 1P/0F、HTMLOptionElement 1P/0F、Document.html 12P/0F → 13 风险页 final-bin solo 全绿（adopted-callback 71P、upgrading 28P、connected/disconnected-callbacks 40P×2、cc-template 1P、cc-fragment-parsing 8P、reactions ChildNode 7P/Document 12P/Node 14P/ParentNode 4P/Range 10P/Selection 1P）。

## 电池判读（两轮纪律）

发射事故一次在案：首射语料残留 4 个 zz 探针页（协议违规：发射前须零 zz），起跑 1min 内按精确 pid（先核 cmdline 归属本仓路径）TERM→KILL 终止＋删页＋rm lock 重射干净；launcher 首版 chmod 400 无执行位秒死 → chmod 500 重射。

### round-1（同 bin，9min 级）

**17956P / 296F / 10T**。

### round-2 终判（同 bin）

**18029P / 296F / 10T**（F∪T 306 键）：

- **r1↔r2 F∪T 306 键字节恒等**（comm 空）。
- 对 k217-r2 锚（311 键）：**GONE=5 恰三靶键**（NamedNodeMap ×3＋with-exceptions ×1＋HTMLOptionElement ×1）、**NEWIN=0**、**Timeout 10=10 恒等**＝零 REG。
- **ΔP −275 页级精确闭合**（python 页级 multiset 实测，非外推）：刀面 **+5**（NamedNodeMap +3、with-exceptions +1、HTMLOptionElement +1）＋ gethtml.html **−280**（截断 wobble 族单页）＝ +5−280 = **−275** ✓（k217 两轮自身 P 摆 +92 同族先例；F 集恒等权威）。

## census

92,498＋5→**92,503**，距 DC-3 线 94,093 差 **1,590**。

终判锚：bin md5 `ec28ddb957cc252a98a0d6168d69fef7`（两轮同 bin）。探针页 zz-k218-* 电池前删净不入库（k198 惯例）。fmt rc=0（纯 .js 刀面，零 .rs 变更留痕）。

## 挂账

reactions 簇残池清空——custom-elements/reactions 已知红键面归零。下一残池按控制面语料普查重排。
