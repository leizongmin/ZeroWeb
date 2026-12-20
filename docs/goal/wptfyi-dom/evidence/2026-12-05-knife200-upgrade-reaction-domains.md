# 刀200（s10k200）证据：custom element 升级反应域补全——upgrading.html 18F 全灭

日期：2026-12-05 ｜ 基线：k199 收编后（census 92,282）｜ 电池 bin `30e5e4470552`（v1）

## 目标页与基线

`custom-elements/upgrading.html`（28 子测）：k199 后 solo 18F/10P。四残 F 簇：

1. **new Document() adopt-back 面**（L80-86 else 臂）：null-ns 元素 adopt 回主文档插入后被误升级——`_zwK119HtmlNs` 把显式 null ns 当 HTML 放行。
2. **createDocument XHTML 两面**（L51/L73 基线断言）：`[[Prototype]]` 期望 HTMLElement.prototype，实得 Element.prototype——R290 回落臂按 contentType（application/xhtml+xml）判，XHTML createDocument 产物被误回落。
3. **iframe 插入面**（L144）：iframe 文档域元素连接面不升级——k117i 门限主文档。
4. **iframe adopt+insert 面**（L186 assert_true instanceof）：主文档 createElement 产物（handle world 章）收养插入 iframe 文档——sel/handle 分支 entry 查询只覆盖主表。

## 刀面（4 文件，part06 净零）

| 文件 | 臂 | 内容 |
|---|---|---|
| part02.js | XML doc createElement | `_zwXmlNode(1, tag)` + ns null + `_attrs` + Element.prototype 链尾（上一轮 WIP，本轮 solo 验证保留；XHR 三面 TypeError 消除） |
| part03.js | `_zwK119HtmlNs` | `ns == null` → `ns === undefined`：显式 null = XML 型文档产物（new Document part03:2988 / createDocument part06:11496 / XHR+SVG part05:2853/2865 各工厂显式 null）判非 HTML；undefined/'' 保守 HTML（plain `_zwMEl` 产物无 own ns 槽）。sel/handle world getter 回落显式 xhtml（part04 R5000 miss 臂）、iframe HTML doc 显式 xhtml（part05）不受影响 |
| part03.js | R290 回落域 | `!_isHtmlDoc` → `doc._docNS === null`：只对显式 null（XML 产物）回落 Element.prototype；XHTML createDocument（_docNS=xhtml）与 cloneNode 形（_makeDetachedDocument 不设 _docNS → undefined → xhtml 缺省）保持 R125 链。首版 `!== xhtml` 对 undefined 误触发（cloned 面矛盾示），订正后与 L33717 defineProperty 缺省同源 |
| part03.js | k117i 门加宽 | `+ _k200Synthetic` 第 5 参门：合成树插入（part05 R177 synthetic docEl appendChild 传入）且 ownerDocument 带 per-realm registry 槽（`_zwCeDocDefault` 非全局非 null 印有 .get）时放行连接面升级 |
| part03.js | sel/handle per-realm 反查 | `_ceEntryFor` miss 后（仅 synthetic 门内）按 walk 栈继承 hint（`_ceInhDoc`，spec adopt 是 pre-insert 步——R177 臂 CE 派发先于 adoptAll330 传播，ownerDocument 此刻仍读旧文档）反查 per-realm registry，entry 形 {ctor} 同 k117f 臂；不写 `_ceEntryByKey` 缓存 |
| part03.js | `_ceRunCtorInner` 第 6 参 | disable-shadow 前置检查（spec upgrade 步 1）：definition.disabledFeatures 含 'shadow' 且 shadowRoot nodeType 11 → NotSupportedError + `_zwReportListenerError` 上报，位次在章前——不盖章不回滚（区别 ctor 抛错面的 k117h 回滚域）。**检查仅 upgrade() API 面激活**：`_ceUpgradeSubtree`/`_ceUpgradeNode` 第 4 参 `_k200Api` 由两 upgrade() 调用点（全局 16724 区 / scoped childInstance 14579 区）置 true，SR 级联递归穿旗；其余升级面（define-walk / _zwCeUpgradeByNameInRoot / _ceUpgradeElIfRegistered / _ceUpgradeNode 连接派发）一律不穿（REG 见下章） |
| part03.js | 全局表兜底收窄 | `_ceUpgradeElIfRegistered`/connect 扫描的 `entry = _ce_registry[tag]` 兜底改按 ownerDocument 的 doc-default registry 条目表（`_zwCeRegEntries.get`）——主文档域零变化，no-bc 文档域 null 不升级（upgrading.html E 面误升级根因） |
| part03.js | define-walk documentElement 根 | R177 合成 docEl 不入 doc.childNodes（R220 双树纪律），doc 根走查 miss 其子树——补 documentElement 根走查（IFR C 面「连接后 define 不升级」）；真实 docEl 重复走查由 P13 章门早退 |
| part05.js | R90 potentially-custom-element 臂 | 表外 valid hyphen 名接口 HTMLElement.prototype（spec html-element-interface-for-potentially-custom-elements；16 面 `[[Prototype]]` 首断言根因——旧落 HTMLUnknownElement 与 k113 toStringTag 臂自相矛盾）。k117h 回滚元素（_zwUserProto 章）先于此分支返回 |
| part05.js | synthetic 标记 | `_ceApplyConn(c, true, doc, false, true)` 第 5 参（唯一传点 = R177 synthetic docEl appendChild） |

## A/B 定谳：counter-construct 是 host 真文档域（REG 回收史）

首版 k117i 门加宽**未加 synthetic 门** → `throw-on-dynamic-markup-insertion-counter-construct.html` 6P/5F REG（HEAD 11P/0F，`/tmp/k200-head-cc.log` 为 HEAD 侧证据——git stash transit A/B）。

机制：counter-construct 的 iframe = `create_window_in_test` **host 真文档**——open/write/close 走 host 引擎，throw-on-dynamic counter 由 **host 解析器升级站**置位（ctor 内 `document.open()` 抛 InvalidStateError 是 host 行为；shim open() 无抛错逻辑）。shim 连接面抢跑（先盖 `_ceUpgraded` 章）→ host 站跳过 → counter 丢失 → `exception=null` 5F（subtest1/2/4/5/6 的 assert_throws_dom 面；subtest3 3-arg open 导航也由 host 承载——k117i 时代「3-arg open 未实现永挂」的 hang 条件已被后续刀消除）。

中间态（A/B 第二腿）：加 applyInFlight 写面守卫仍 6P/5F → REG 源非守卫而是门加宽本身；删守卫、加 synthetic 门 → 11P/0F 恢复。part06 close() 旗标（`__zwDocWriteApplyInFlight`）随守卫删除净零。

## Solo 验证矩阵（修复 bin，逐页单跑）

| 页 | 修复后 | k199-v2 电池锚 | 判读 |
|---|---|---|---|
| upgrading.html | **28P/0F** | （基线 18F） | 靶页全灭 |
| counter-construct | 11P/0F | 11P/0F | 恒等（REG 回收确认） |
| counter-reactions | 11P/0F | 11P/0F | 恒等 |
| adopted-callback | 71P/0F | 71P/0F | 恒等 |
| Document-createElement (wc) | 36P/0F | — | 全绿 |
| upgrading-parser-created-element | 5P/1F | 4P/2F | F 集子集（「upgrade candidates map」F→P 增益） |
| Node-cloneNode (upgrading/) | 7P/2F | 7P/3F | −1F 净增益 |
| Node-cloneNode-customized / Document-importNode ×2 | 0-1P/1-2F | 同形 | 恒等（solo 显行截断域） |
| parser-uses-registry-of-owner-document | 6P/4F | 6P/4F | 恒等 |
| parser-constructs / parser-fallsback | 2P/0F / 4P/0F | 同 | 恒等 |
| upgrade-custom-element-error-event | 2P/0F | 2P/0F | 恒等（k117h 回滚面零触碰确认） |
| dom：Node-cloneNode / Document-constructor / Node-properties / HTMLNess | 135/5/726/1 P 全 0F | 逐页恒等 | 零漂移 |

## REG 二：disable-shadow 检查面泄漏 → declarative-with-disabled-shadow 挂死（v1→v2 修复史）

首版检查穿透三调用点（define-walk / `_zwCeUpgradeByNameInRoot` / `_ceUpgradeNode` 全部调用面）→ wc 腿电池 + solo 复跑 `shadow-dom/declarative/declarative-with-disabled-shadow.html` 页级 Timeout（`tests:0 loaded:false phase:4`＝解析中断，harness 零注册；anchor 形 6/6 历史 1F）。

**二分定谳**（探针页三变体，修复前 bin）：disabledFeatures CE **且** DSR 模板并存才挂；两条件单缺均完成。机制：`_ceUpgradeNode` 是共享升级原语——连接/解析升级面与 upgrade() API walk（`_ceUpgradeSubtree` 逐元素派发）都经它执行 ctor；engine DSR 物化（Rust 侧 parse 时）不查 disabledFeatures（缺口在册＝anchor 1F 根因）→ 元素升级时已带 SR → 检查命中 **return 不盖章** → 元素留为永久候选，shim/host 双站重试 → 解析挂死。host 真文档 parser 升级站不穿第 6 参，误穿点在 shim `_ceUpgradeNode`。

**修复 v2**：面级旗标穿透（`_k200Api`）收窄到 upgrade() API 两调用点；define-walk/`_zwCeUpgradeByNameInRoot`/`_ceUpgradeElIfRegistered` 第 6 参全部摘除。首版窄化（全摘除仅留 15124）曾使 upgrading.html shadow-disabled 子测回退 1F——该页全局 `customElements.upgrade()` 实际走 `_ceUpgradeSubtree`→`_ceUpgradeNode`，不经 `_zwCeUpgradeByNameInRoot`（后者只服务 initialize 面）；拓扑实测订正后修复。终态 solo：upgrading.html **28P/0F**（含 shadow-disabled API 子测）＋ disabled-shadow **0P/1F/0T**（anchor 形）＋探针三变体全完成。

判读要点：面特定语义（仅显式 API 调用才有的升级前置检查）不能经共享升级原语的既有参数穿透——须独立旗标从 API 入口显式穿透，递归级联同步穿。

## 电池终判（v1 bin 30e5e4470552，冻结拼接 md5 5dc29cc0；18:37:52–19:00:44）

三腿 vs k199-v2 锚（LC_ALL=C 提取、多重集 comm）：

- **wc**：F 514→492（−22）且 F only-new=**0**（零 REG 候选）。−22 = upgrading ×18 ＋ Document-createElementNS ×1 ＋ registries/scoped-registry-initialize-upgrades ×1 ＋ upgrading-parser-created-element ×1 ＋ declarative-with-disabled 页行 Fail→Timeout ×1。P 17798→17795 ＝ +21 增益转化（同上四页）−24 gethtml.html 截断抖动（已知噪声族）。T 10→11（仅 declarative-with-disabled）。
- **domparsing**：1441P/104F/1T 双侧恒等，F/T 序列 SET-IDENTICAL（105 行 0 diff）。
- **dom**：F 4→4 恒等（only-new=0）；P 60222→60223（deleteData −94 / dataChange +95＝Range-mutations 截断噪声族）；T 4→5（deleteData 新 T＝同族噪声非刀面）。

### wc v2 终判（fix v2 bin `86ba23fef7c5`，拼接 md5 `8919d98d01c4fc2f`；19:09:50–19:18:16）

vs k199-v2 锚（zz-* 探针页剔除——兄弟席 4 页随语料扫入不入判读；LC_ALL=C sort 后 comm）：

- **F 514→493（−21）且 F only-new=0（零 REG）**；F only-old 恰 21＝四增益页（upgrading ×18／parser-created ×1／scoped-registry-initialize ×1／Document-createElementNS ×1）。v1 的 disabled-shadow Fail→Timeout 行在 v2 复原为 Fail（锚形）——挂死 REG 闭环。
- **T 10→10 恒等，Timeout 页名差为空**（disabled-shadow 不再 Timeout）。
- P 17798→17753（−45）＝+21 增益转化（恰四页）−66 gethtml.html 截断抖动（本抽窗口，家族 0..−421 在案噪声）。ΔP 增益 +21 = −ΔF −21 精确闭合。
- 靶页终态：upgrading.html **28P/0F**、declarative-with-disabled-shadow 0P/**1F**/0T（锚形）、upgrading-parser-created 5P/1F、scoped-registry-initialize-upgrades 11P/1F、Document-createElementNS 4P/0F。
- domparsing/dom 腿 v1 判读对 v2 bin 继续有效：v2 ⊂ v1 检查激活面（仅移除非 API 面检查），v1 在该两腿 F 集恒等零迁移 ⇒ v2 同域零行为差（单调性论证）；两腿语料无 disabledFeatures×SR 面。

## 挂起 REG 归因与并行修复（writer-fix 席）

declarative-with-disabled-shadow.html 电池＋solo×2 稳定 Timeout（tests:0 loaded:false）。本席探针切分未复现后，并行 writer-fix 席（session 另一轮）定谳：disable-shadow 前置检查第 6 参穿 4 调用点 → 解析/连接站也命中 ＋ engine DSR 物化不查 disabledFeatures（在册缺口）→ 带 SR 元素永久候选 → shim/host 双站重试挂死；修复＝收窄仅 upgrade()/initialize API 面（part03 19:08 落码，NOTICE-k200-writer-fix-20261205）。本席核验：修复 bin（69bc10cf）该页 solo ×2＝1 Fail 锚形（`/tmp/k200-0286d72c-reply.md` 回执含 upgrading.html 27P/1F API 面残余缺口提示＋v1 判读数据移交）。wc v2 重跑与 master.md 收账归 writer 席。

**writer 席后续（v2 终形，超越上段中间态）**：核验席所报 upgrading.html 27P/1F 残余＝中间态收窄（全摘仅留 `_zwCeUpgradeByNameInRoot`）不含真 API walk 所致——全局 `customElements.upgrade()` 实际走 `_ceUpgradeSubtree`→`_ceUpgradeNode`（`_zwCeUpgradeByNameInRoot` 只服务 initialize 面）。终形改面级旗标 `_k200Api` 穿透（两 upgrade() 调用点置 true，SR 级联递归穿旗；initialize/define/连接面一律不穿，上段「upgrade()/initialize」表述按此订正）。solo 终态：upgrading.html **28P/0F**（残余子测回绿）＋ disabled-shadow **0P/1F/0T**（锚形）＋ 探针三变体全完成（19:08 修复 bin `86ba23fef7c5`）。

## 门禁

- fmt 全树零 diff（本轮 .rs 零改动；tests.rs R4443 属兄弟渲染流域不代提交，k199 先例）
- 拼接 shim `node --check` OK（205,880 行）
- 探针两页（zz-k200-probe / zz-k200b-probe）发射前出清，备份 `/tmp/k200-zz-k200*.html.bak`
- 发布器 bin 冻结断言：`_k200Synthetic=5`、`ApplyInFlight=0`（python bytes count）
