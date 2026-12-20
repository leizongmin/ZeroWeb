# 刀k243：template contents owner 域三修（自指＋adopt 翻转＋宿主循环门）

日期：2026-12-07　流：wptfyi-dom　前序：刀k242（875764fce 查询同步窗重排＋比较器游标）

## 挂账来源

k242 电池 wc armB F 池聚合（205 行页面级谱）：`the-template-element` 簇 30F/10 页＝最大单机制簇（htmlconstructor 18F、registries 16F 分列二三）。solo 十页复跑与电池构成一致。

## 机制定谳链（k242 bin 4e4f3438 上三步 probe 递进）

1. **probe1（现状全景）**：A 面＝XML（XHTML）文档 `body.innerHTML` setter 无产树（`A.t=MISSING`，9F XHTML 组根因——另刀）；B 面＝HTML 文档 template 走视图实现；C 面＝`content.ownerDocument` 是独立 inert owner 文档（`_zwTplOwnerDocFor` 映射，spec 正确）；**D 面＝adopt 后 content.ownerDocument 不翻转**（`odBefore===odAfter` true）。
2. **probe2（断言点现值，独立 fixture 版）**：E 面＝content 视图 appendChild 宿主祖先**不抛**（四臂三红——`span.appendChild(tmpl)` 一臂既有检测恰中）；F 面＝`adoptNode(tmpl.content)` 返回同一对象但 `content.ownerDocument !== new_doc`（force 缺失）；G 面＝template 跨文档 appendChild 后 `content.od.flipped=false`、与新 doc2 template 的 owner 不共享、`div.od===content.od=false`；**H 面＝嵌套 template 的 `inner.content.od !== outer.content.od`**（自指缺失——WPT node-document-changes 81 行断言要求恒等＝owner 文档自身即自己的 contents owner）。
3. **probe3（hierarcy test2 逐步）**：test2 红点推进定位（before「Cannot read innerHTML null」→ after「Illegal invocation」）＝前段 adopt/throws 断言已被本刀收口，炸点后移到**视图子跨文档 body append 后的序列化/环境面**（既有缺口，挂账）；另 runner 侧 `zz-k243-probe3` 页触发 `_forEach_windows undefined.parent`（runner window 枚举对探针页形态的既有问题，非刀面）。

## 根因

三个独立缺口，共享「appropriate template contents owner document」域（https://html.spec.whatwg.org/multipage/scripting.html#template-contents-owner-document）：

1. **owner 文档不自指**：`_zwTplOwnerDocFor(srcDoc)` 对 owner 文档自身再派生新 owner（应返回自身）——嵌套 template 的 contents owner 恒等断言红。
2. **翻转缺失**：两域 content 视图（part03 plain `node._zwContentsOwnerDoc`／part04 sel `proxy._zwTplOwnerDoc`）首读缓存后永不重算——template 元素 adopt/append 跨文档移动后 content 的 ownerDocument 与 contents 子树印章（`_zwRestampTplOwnerDoc`）停留旧域。
3. **宿主循环门缺失**：content 视图与 content 子树内元素的 appendChild/insertBefore 不检测「appendee 子树含宿主 template」＝把 template 包进自身 contents 的循环（WPT hierarcy 四臂）。

## 刀面（part03 +115/−5＋part04 +39/−1＝+154/−6，域外不扩）

- **D1 自指**（part03 `_zwTplOwnerDocFor`）：srcDoc 带 `__zwIsTplContentsOwnerDoc` 印即返回自身；新建 owner doc 盖印。
- **D2 翻转现算**（两视图 ownerDocument getter 三态）：force 槽（adoptNode 显式 adopt）＞翻转现算（`_zwContentsOwnerDocSrc`/`_zwTplOwnerDocSrc` 与当下 host.ownerDocument identity 比较，变则重算＋`_zwRestampTplOwnerDoc` 子树跟随）＞缓存（同源热路径零重算）。**门必须放视图自身 getter**——content getter 有 `_zwContentView` 缓存短路，构建期门只在首读跑（首轮门位置教训）。
- **D3 force 槽**（part03 plain adoptNode 臂 `_rAnAdoptFn`）：nodeType 11 且 `__zwTplContentViewSlot===true` 的 adoptee 写 `__zwOwnerDocForce`（spec adopt 步骤直接改 fragment 的 node document）；普通 fragment（无视图标志）沿既有 1/3/8 通用重指分支。
- **E 宿主循环门**：helper `_zwTplContentHostCycle(c, host)`（递归 identity）＋`_zwTplContentsElementGuard(self, c)`（this 父链含 `__zwTplContentViewSlot` 视图才激活——工厂域普通 append 热路径只多一条父链扫描，主文档页面元素不经本域成本收敛）；两视图 appendChild/insertBefore（part03 plain＋part04 sel）＋`_zwMElAppendChild`/`_zwMElInsertBefore`（content 子树内元素 append 面，hierarcy 第三/四臂）四处插入。视图对象加 `__zwTplHost`（proxy/node）供元素门反查宿主。
- **spec 链接**：the-template-element contents owner document（上）＋concept-node-adopt（https://dom.spec.whatwg.org/#concept-node-adopt）＋concept-node-pre-insert 循环检查域。

## 验证

### probe 复验（k243 bin 6c033853）

- probe2 全翻：E 四臂全 HierarchyRequestError；F `ident=true`＋`content.od===new_doc=true`＋adopt 后 append 仍 throw；G `flipped=true`＋`content.od===fresh-doc2-template.owner=true`（同域共享）＋`div.od===content.od=true`；H `inner.content.od===outer.content.od=true`（自指）＋`hs.od===inner.content.od=true`。
- probe3：test2 红点推进定位（见定谳链 3）。

### solo 十红页（arm A＝k242 bin vs arm B＝k243 bin）

| 页 | arm A | arm B | 判 |
|---|---|---|---|
| node-document-changes.html | 1P/5F | **6P/0F** | ✅ +5 全翻 |
| template-content-node-document.html | 1P/2F | **3P/0F** | ✅ +2 全翻 |
| additions-to-the-steps-to-clone-a-node/templates-copy-document-owner.html | 4P/1F | **5P/0F** | ✅ +1 全翻 |
| template-content-hierarcy.html | 1P/2F | 1P/**1F** | ✅ +1（test1 throw 四臂全绿；test2 挂账——视图子跨文档 append 序列化面） |
| additions-to-parsing-xhtml-documents/node-document.html | 0P/5F | 0P/5F | 不在射程（XML innerHTML 面） |
| additions-to-parsing-xhtml-documents/template-child-nodes.html | 0P/4F | 0P/4F | 同上 |
| template-as-a-descendant.html | 8P/4F | 8P/4F | 不在射程（HEAD/FRAMESET 解析插入模式） |
| template-descendant-frameset.html | 0P/3F | 0P/3F | 同上 |
| additions-to-serializing-xhtml-documents/outerhtml.html | 0P/3F | 0P/3F | 不在射程（XML 序列化） |
| serializing-html-templates/outerhtml.html | 2P/1F | 2P/1F | 不在射程（序列化） |

**+9F 翻绿候选**。hierarcy test2 断言推进证据：红消息 `Cannot read properties of null (reading 'innerHTML')` → `Illegal invocation`（before/after 对比，红点后移＝前段收口）。

### 已绿波及页对照（双臂页面级，REG 面）

`_zwTplOwnerDocFor` 自指与 getter 三态、循环门的波及面——9 页双臂恒等全绿：template-contents-owner-test-001（2P）/002（3P）/document-type（4P）、innerhtml-on-templates/innerhtml（4P）、template-content（216P）、content-attribute（7P）、template-descendant-body/head（各 1P）、template-table-crash（1P）。

### 电池 A/B（判读 bin）

- arm A＝`/tmp/k242-bin`（md5 `4e4f3438`，HEAD 875764fce 基线）
- arm B＝`/tmp/k243-bin`（md5 `6c033853`，k243 刀面）
- 编排＝`/tmp/k243-ab.sh`：双 bin md5 门禁＋探针页在树预检 ABORT＋test-guard 2400s 墙钟，wc→dom 双语料四腿串行；detached watcher `/tmp/k243-ab.done`（CC 退出级联免疫形态）。

### 电池 A/B 判读（python 直读原始日志逐页 P/F/T 表，页面级带页名为权威）

- wc 语料（363 页恒等）：armA 18,045P/205F/8T、armB 16,884P/192F/8T——F/T 页 diff 恰 5 页：
  - **本刀增益 4 页（+9P/−9F，与 solo 十页判读精确闭合）**：node-document-changes 1P/5F→6P/0F、template-content-node-document 1P/2F→3P/0F、templates-copy-document-owner 4P/1F→5P/0F、template-content-hierarcy 0P/2F→1P/1F。
  - declarative-shadow-dom-opt-in.html：110P/5F/1T→88P/1F/1T——双臂总行 116→90（−26 行）＋T1 恒＝**截断假增益**（F 行落在截断段未打印），不计增益。
  - gethtml.html P 3,510→2,362（−1148）＝整页 Timeout 页预算截断浮动族（k242 同页 +107 反向漂移同族），不计增益。
  - wc F 净 −13＝−9（本刀增益）−4（opt-in 截断假象）。
- dom 语料（380 页恒等）：armA 57,647P/2F/4T、armB 57,661P/2F/4T——**F/T 页集完全恒等 REG=0**（本轮 dom F=2 双臂恒等；k242 轮 3F 的 held-strongly 时敏页本轮双臂同态，非刀面域）；ΔP +14 落 Range-mutations 双页截断抖动域（xmlComment.replaceData 子测名 NEW 11＝截断浮动伪影）。
- 双臂日志尾同页（reflect-html-for.tentative.html）＝双臂全程完整，armB 非中途死。

**增益 +9P/−9F → census 92,668 → 92,677**（距 DC-3 ≥94,093 = 1,416）。

## 挂账

1. **XML（XHTML）文档 innerHTML 面**（probe1 A 面 `A.t=MISSING`）：node-document 5F＋template-child-nodes 4F＋outerhtml XHTML 3F——XML fragment 解析＋template 子节点搬移，整面特性另刀。
2. **HEAD/FRAMESET 插入模式**（as-a-descendant 4F＋descendant-frameset 3F）：template 在 frameset 上下文应被忽略、HEAD innerHTML 装配——HTML 解析器插入模式面另刀。
3. **序列化面**（serializing-html-templates 1F＋XHTML outerhtml 混合）：serializing HTML fragment 算法 template contents 代替本体。
4. **hierarcy test2 残红**（1F）：`new_doc.body.appendChild(tmpl.content)` 视图子展平跨文档后「Illegal invocation」——视图子序列化/环境面，独立缺口。
5. runner 侧：`zz-k243-probe3` 形探针页触发 `_forEach_windows undefined.parent`（test() 声明期 window 枚举）——非刀面，record-only。

## 环境备注

- bin 构建入口＝`cargo build --release -p zero-wpt-runner`（包名 `zero-wpt-runner` 在 tests/wpt-runner/；`--bin wpt-runner` 不存在＝no bin target）。RUSTY_V8_ARCHIVE 必须。
- solo 调用 cwd 必须主树根（`tests/wpt-runner` 下跑报 `load testharness.js No such file or directory`）。
- 探针页 zz-k243-probe1/2/3.html 跑后删除（k241/k242 先例——wpt-data gitignored 不入库）。
- shim 拼接语法检查：按 `generate_js_dom_shim`（js_dom_bridge.rs:7340）34 个 include_str 顺序拼接 10,955,385 字节，`node --check` SHIM-SYNTAX-OK。numstat 以 `git diff --numstat` 实测为准（part03 +115/−5、part04 +39/−1；条目初稿误记 +75/−6/+42/−2 已修正）。
