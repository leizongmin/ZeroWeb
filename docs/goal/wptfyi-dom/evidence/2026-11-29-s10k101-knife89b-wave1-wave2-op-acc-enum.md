# 刀89-B：原型操作/访问器 enumerable B 档分级开放＋写点迁移（s10k101）

日期：2026-11-29 ｜ Wave1 `_defOp` e:true 全量＋Wave2 五接口访问器升级＋写点迁移 10 处＋89A 活虫顺修 3 处 ｜ 源指纹：part16 `001038d04790`／part03 `7bb71c79…`／part02 `60c10c80…`／part06 `5947912e…`

## 刀面

### Wave 1（solo1 已验，F 979→875）

`_defOp` 操作路由 enumerable 全量开放（含 B 档 11 接口）：操作路由函数无 instanceof 依赖，readonly 落槽语义与操作无关。solo1 判读 **ADDED=0/REMOVED=104**（总测试数 2,669 恒等）。

### Wave 2（solo2 本轮）

`_k89EnumFalse` 收窄至 6 接口（EventTarget/Event/CustomEvent/NodeList/HTMLCollection/NamedNodeMap），**Node/Element/Document/XMLDocument/CharacterData 访问器升级**（e:true＋instanceof guard＋get/set 命名＋readonly set:undefined）。

**写点迁移 10 处**（升级形 accessor set:undefined 后「赋值沿链找 setter」静默丢——89A v1 事故 378-ADDED 同根因，defineProperty own 直落）：

| 位 | 成员 | 判据 |
|---|---|---|
| part03 `_zwMEl` classList | Element.classList | _zwMEl 接线后赋值（89A v1 132 行族） |
| part03 detached `createElementNS` ×5 | namespaceURI/prefix/tagName/nodeName/localName | _zwMEl 产物造后 stamping（89A v1 221 行族）；nodeValue writable/ownerDocument 无 accessor 不迁 |
| part03 `_zwDocCreateElementFor` ×2 | namespaceURI/prefix | 同（foreignPara1/2.prefix 断言面） |
| part03 `deepClone` | namespaceURI | 克隆件同走原型 accessor |
| part02 innerHTML text 重建 | parentNode | _zwMText 接线 Text.prototype→Node 链 |

**89A 活虫顺修 3 处**（A 档 Attr accessor set:undefined 后造后重赋静默丢——89A 迁移只修了工厂内 6 字段，漏了造后重赋点；v1 案卷盲区＝语料未覆盖）：

| 位 | 路径 |
|---|---|
| part03 R132 `getAttributeNS` | NS 元数据三联（prefix/namespaceURI/localName） |
| part03 `cloneNode` Attr 分支 | 同三联（try 包裹静默丢） |
| part06 `createAttributeNS` | 同三联双臂 |

## 留档决策（审计驱动收窄）

- **Event/CustomEvent/EventTarget**：solo2 死形实证 `Event.prototype.target` 在 `_defAcc` 挂载面（"property should be enumerable"）——升级即断。写点面 30+ 处（_makeEvent M3 原型接线产物＝dispatch 热路径 ev.target/currentTarget/eventPhase、_zwIDBEvent 工厂内 this 赋值 6 行、initEvent/initCustomEvent 重置面、CustomEvent 构造器 detail 补 null、ToggleEvent isTrusted/target）接收者接线状态未全谱判，另立独立刀位（先全谱核接线工厂 × dispatch 槽直写域）。
- **Node**：solo2 REMOVED 中 Node=0——Node.prototype 成员为旧挂载 accessor（part03:13322 isConnected 等 R 系原型实现），`name in proto` 守卫全跳过。升级须「就地覆盖重定义」（89A NodeIterator/TreeWalker 先例形）＝旧 getter/setter 承重路径替换，写点面全谱另审计，独立刀位。
- **NodeList/HTMLCollection**：querySelectorAll/HC 工厂众多，length 写点面未全谱（asNodeList proxy trap 形安全已证）。
- **NamedNodeMap**：instanceof:false 未修前不能加 receiver guard（89A 案卷在档）。

## 验证链

### solo（idlharness 两页过滤）

| 迭代 | P/F | Δ | 判据 |
|---|---|---|---|
| 89A 基线 | 1,690/979 | — | /tmp/k89b-base.s |
| solo1（Wave1） | 1,794/875 | ADDED=0/REMOVED=104 | /tmp/k89b-F1.s |
| solo2（Wave2） | 1,866/803 | **ADDED=0/REMOVED=72** | /tmp/k89b-F2.s |

REMOVED 72 构成：Element 34＋Document 30＋CharacterData 8（×2 页）——纯升级接口 attribute 断言翻面，零行为行混入。总测试数 2,669 恒等。EXIT=2 为 runner 带失败退出常态（前轮先例在档）。

### 电池四腿（首射 14:24-14:41Z，混源二进制＝迁移未完态，非最终态）

| 腿 | P/F | 对 k88 基线 | 判读 |
|---|---|---|---|
| san | 773P/5F | ADDED=0/REMOVED=0 | **恒等** ✓ |
| dom | —（969F 对 k89v2） | ADDED=156/REMOVED=176 | **contentType undefined 单根因链**（协同席 part06 迁移落盘前混源）——classList 132 行族修好实证（ADDED 零 events 行；Event 留档决策成立） |
| tt | 2288P/16F | ADDED=2/REMOVED=0（总测试数 +2：14→16） | onfullscreen* ×2＝**枚举暴露假阴性缺口**（见下节归因），非拦截链回归 |
| ref | 725/725 | rc=0 | **恒等** ✓ |

dom ADDED 156 归因链（全部指向 contentType undefined）：createDocument 137（metadata 断言 `application/xml` vs undefined ＋ createElement isHtmlDoc 误判下游）＋Document-constructor 2＋Node-properties 6（xmlDoc/foreignDoc contentType＋detached/xmlElement tagName/nodeName——_zwDocCreateElementFor isHtmlDoc 下游）＋Document-createAttribute 3（isHtmlDoc 判定下游）＋其余零散 8 同链。

### tt +2 定谳（枚举暴露假阴性缺口——升级面揭示真名单缺口，非回归）

`trusted-types-event-handlers.html` 48-58 行用 `for (name in div.__proto__)` 枚举 Element.prototype **动态生成** on* 断言（页面注释明言设计意图＝"query an HTML element about which attributes it knows"，靠枚举发现漏配）：

- **基线**：on* accessor enumerable:false → 枚举不出 onfullscreenchange/onfullscreenerror → 两 test **未生成**（基线册 14 行）——基线「恒等」实为缺口隐身。
- **升级后**：e:true → 枚举暴露 → 断言 `element.setAttribute(name, "2+2")` 应 throw → part13:71 名单（Fullscreen API handler 是 HTML spec event handler 内容属性表成员）无此二条 → part14 `__zwTtAttrSinkData` return null 不拦 → Fail。
- **真缺口与修复**（协同席 22:53Z 落盘，本席核验）：part13 sanitizer 名单＋part12 getAttributeType 同表副本各补 onfullscreenchange/onfullscreenerror。核验四项：两副本同步 ✓；同表字面全谱仅两处（part14 消费 `__zwSanEventHandlers` 导出无需改）✓；IDL 表 on* 全集闭环——onabort（AbortSignal）/onslotchange（ShadowRoot）均非 Element 链不在枚举域、名单语义（HTML 元素内容属性）不含 ✓；名单补后 sanitizer 删面同向（剥 onfullscreen* 内联属性＝安全正确向）✓。
- **重射期望**：tt 腿对 k88 基线 ADDED=0 且总测试数 +2（两新 test Pass）；若仍 F＝名单未编入二进制，核构建时序。

**双执行体协同**：本席 Element/Node stamping 10 处＋89A 活虫 3 处；协同席 R2815 工厂尾接线域 contentType 面（part03 构造器/doctype 工厂/_zwDocCreateElementFor contentType＋part05 五处＋part06 createDocument/createHTMLDocument＋part13 _k14dt.parentNode）。互补无碰撞（hunk 域不相交）。关键审计教训：`_makeDetachedDocument` 函数尾 R2815 接线 Document.prototype 为**既存代码**（grep 区间遗漏函数尾），v1 案卷 xmlDoc.contentType 断言由此全解。

## 残面挂账

- Event/CustomEvent/EventTarget 升级刀位（~52 行电池域）：先全谱判 dispatch 写点接收者
- Node 覆盖重定义刀位（~126 行电池域）：旧挂载 accessor 就地替换＋写点全谱
- NodeList/HTMLCollection length 面（~7 行）
- 89A 活虫模式挂账：A 档工厂「造后重赋」点全谱复核（本刀修 3 处为 v1 案卷盲区，可能仍有未爆点）

## 电池终态（v3 全迁移二进制＋v4 part04 修复二进制）

### v3（14:58-15:15Z，首个全迁移二进制 2e8c277f，src freeze 7 文件＝A/B 席树逐字节恒等）

| 腿 | 判读 |
|---|---|
| san | EXIT=2，102,780 字节与首射恒等 ✓ |
| dom | ADDED=156→**2**／REMOVED=176——contentType 迁移生效，剩 2 行单列归因（下节） |
| tt | ADDED=0/REMOVED=0，F=14 恒等，Pass=2,290（+2 恰预测），onfullscreenchange/onfullscreenerror 两新测试 **Pass**（枚举暴露＋名单修复闭环） |
| ref | EXIT=0 恒等 ✓ |

### v3 dom 剩 2 行归因＋cloneNode 根因 A/B 定谳

1. `zz-k89b2-probe.html :: probe4`＝B 席探针页遗留（语料域 gitignored 文件，已删，非语料回归）。
2. `Node-cloneNode-svg.html :: cloned <use>`（assert prefix expected null got undefined）＝**真回归**。A 席 stash 窗 HEAD 二进制 A/B 实证：
   - HEAD：克隆 `<use>` own keys **含 prefix**——桥接回填写点（part04 守卫赋值形）被 89A B 档 legacy setter 接住（`_slot` own 直落）。
   - Wave2 树：own keys 无 prefix，Element.prototype prefix accessor 呈升级形（e:true＋set:undefined），strict 赋值 TypeError 直证 set:undefined；deleg getter own 缺席返回 undefined。
   - 根因＝**part04 `if (node.prefix === undefined) node.prefix = null` 守卫赋值形被升级档 set:undefined 静默丢**——89A v1「造后重赋」同模式第 4 例（v1 案卷盲区再现：solo idlharness 对克隆桥接回填零覆盖）。A 席初判命名「写点迁移 10 处」漏此点＝写点审计只扫 part03 域，part04 同型块漏检（审计方法教训：写点全谱 grep 须跨全 shim 文件非单文件）。
   - 修复＝协同席独立归因落盘（A 席 stash 窗期间 part04 M）：prefix/localName 两行 defineProperty own 直落。同块 namespaceURI 由 _zwMEl 字面量 own 兜底（守卫恒 false 零暴露）。

### v4（15:30-15:47Z，part04 修复二进制 adb8e1ba）

| 腿 | 判读 |
|---|---|
| san | EXIT=2，102,780 字节恒等（三连恒等：v2/v3/v4）✓ |
| dom | 对 v3 名册：**真语料 ADDED=0**／REMOVED=2＝cloneNode <use> 修复兑现＋B 席探针页删除；ADDED 5 行全为 A 席探针页 zz-k89b2b/2c 的 DUMP-by-fail 设计行（判读剥离，页已删） |
| tt | ADDED=0/REMOVED=0，F=14 恒等，Pass=2,290，onfullscreen×2 Pass（与 v3 恒等）✓ |
| ref | EXIT=0 ✓ |

三件套绑定：v4 src freeze 8 文件（含 part04 d41f8ab6）与树 md5 逐字节恒等；BIN_MD5=adb8e1ba 含 Wave2（「克隆件同走」）＋part04 修复（「造后重赋迁移模式第 4 例」）双特征串 grep 各 =1。

### 流程披露（A 席，无损害）

A 席 stash 窗（HEAD 构建 A/B 期间）cp 恢复 target/release/zero-wpt-runner：save 时刻捕获的实为 B 席 part04 修复后构建（adb8e1ba，非 v3 的 2e8c277f，命名误 v3）；恢复字节与 B 席构建逐字节恒等→v4 prebuild 0.19s 缓存命中即此二进制→v4 有效未毒化。教训入档：共享 clone 发射窗禁 cp target/release；save/restore 须核 save 时刻 md5 与假想态一致性（「发射窗 TARGET 换字节」本次为良性实例）。

## 残面挂账（更新）

- Event/CustomEvent/EventTarget 升级刀位（~52 行电池域）：先全谱判 dispatch 写点接收者
- Node 覆盖重定义刀位（~126 行电池域）：旧挂载 accessor 就地替换＋写点全谱
- NodeList/HTMLCollection length 面（~7 行）
- 89A 活虫模式挂账：**写点全谱审计必须跨全 shim 文件**（本刀 part04 第 4 例＝part03 单文件审计漏检实证）；其余文件同型守卫赋值块未全谱复核

## Rust 钉门（cargo test -p zero-engine，test-guard 门禁在飞）

首射 8F。HEAD A/B 归因（stash 窗 SHA 9c0f7e1f，HEAD 二进制 44.73s 构建）：

| 钉 | 判读 |
|---|---|
| xpath_r2981／event_r138／expando_r3046／t8g_npo／treewalker_r41／wc_m1_ce_reactions | **HEAD 既有红**（89A 落库态已红，属他流域，只提及不修） |
| test_s10k2_dsr_contents_pins（「nosr」）／wc_m1_factory_shadow_mutation_and_clone_template_content（「inShadow:no」） | **刀89-B 真回归**＝shadow 域造后赋值第 5 例 |

根因＝`X.shadowRoot = …` 造后赋值被升级档 Element.prototype accessor set:undefined 静默丢（HEAD 下走 B 档 legacy setter `_slot` own 直落，升级后静默丢→deleg getter 读 null）。全谱审计（`.shadowRoot =` 跨 32 parts）：**恰 4 处写点**＋1 处无关字面量（part03:12040 对象字面量推信号数组）：

| 写点 | 例号 | 域 |
|---|---|---|
| part03:2248 attachShadow 工厂域 `el194.shadowRoot = shadow` | 第 5 例 | wc_m1_factory 钉路径 |
| part05:4099 R179 轻量 attachShadow `el.shadowRoot = open?shadow:null` | 第 8 例（补漏） | 电池钉未覆盖，防御迁移（closed 写 null 面同丢） |
| part05:7313 DSR 物化 `host.shadowRoot = root` | 第 6 例 | dsr_contents_pins 钉路径 |
| part05:7349 setHTMLUnsafe 转登 wrap `dstProxy.shadowRoot = _wrapHandle(rootHandle)` | 第 7 例 | 同模式（电池钉未覆盖，防御迁移） |

迁移均 defineProperty own 直落（描述符 `{writable:true, enumerable:true, configurable:true}` 对齐 part16 `_slot`；closed 臂 value null 与 HEAD legacy own 槽语义恒等）。src freeze：part03 e4503b88／part05 7cfa78a7→**第 8 例补落后 part05 d533631995**（终态）。

**审计勘误教训（第 8 例漏检复盘）**：首轮归因 grep 恰 4 处（16:01Z 回执在档），后续席复核误记「恰 3 处」（wave2-coord 00:07Z）并据此冻结 src freeze 7cfa78a7——4099 为 R179 轻量工厂路径，电池/钉域均未覆盖故三跑零暴露，靠重放原始 grep 复原。v5/v5r 判读域（3 例修复）对 dom/tt/ref 电池面**仍有效**（语料不触 4099 路径＝ADDED=0 反证维持），第 8 例属防御迁移；钉门以 v6 终态判读（下节）。

### 钉门终态

- 双钉复跑（v5r，16:07Z，编译 48.36s）：**2 passed / 0 failed**（`test_s10k2_dsr_contents_pins` ✓＋`wc_m1_factory_shadow_mutation_and_clone_template_content` ✓）——修复兑现。
- 全 crate 复跑（16:08Z，20.39s）：**4393 passed / 6 failed**——6F 恰为上表 HEAD 既有红集恒等（xpath_r2981/event_r138/expando_r3046/t8g_npo/treewalker_r41/wc_m1_ce_reactions），**零新增红**＝shadow 迁移面全净，8F−2 修复=6 既有闭合。
- **v6 终态复跑（16:11Z，第 8 例补落后，src part03 e4503b88＋part05 d533631995，test-guard 门禁）**：**4393 passed / 6 failed 恒等**——6F 与 v5-full 同集恒等、零新增红；双钉含于 4393 绿面（raw log `...ok` 双计数 =1 各）。EXIT=101 为带既有红退出常态。组合 shim（32 parts 按 js_dom_bridge.rs 拼接序）`node --check` OK。

### r3046 钉期望过时定谳（独立刀位挂账，本刀不修）

`test_expando_enumeration_r3046`（part13.rs:1853）钉 `'id' in el === false`（注释「reflected 非 own，pre-existing 不变」）——Wave2 将 id 标准化为 Element.prototype IDL accessor 后 `'id' in el` 沿链命中 true＝Chrome 对齐正确形（WPT idlharness 电池 REMOVED 翻面已接受）。**修法＝钉期望改 true＋注释更新（`el.id` 读值 'd' 断言保持）**，属 89A 落库态既有红（HEAD 即红非本刀致），按「他刀债只提及不修」纪律挂独立 1 行钉测订正刀位。

### 流程披露（v5 首射编译 101＝stash pop 冲突残留，已闭环零损失）

v5 首射 `could not compile zero-engine`＝`js_dom_bridge_tests.rs` 处于 stash pop 冲突态（`<<<<<<< Updated upstream` 490 行 s10k5+ 常驻钉测清单 vs `>>>>>>> Stashed changes` 空）——A 席 stash 窗 pop --index 时该文件在 stash 内呈旧态撞工作树 HEAD 态。核验：去 3 标记行后与 HEAD blob 5d2c8108 **逐字节恒等**→`git checkout HEAD --` 解除 UU，零信息损失、无他人刀可抹。教训：stash pop 后除暂存态核验外须核 UU 路径（`git status` Unmerged 段），冲突文件会静默毒化下一次 cargo 编译。

## 残面挂账（更新 2）

- Event/CustomEvent/EventTarget 升级刀位（~52 行电池域）：先全谱判 dispatch 写点接收者
- Node 覆盖重定义刀位（~126 行电池域）：旧挂载 accessor 就地替换＋写点全谱
- NodeList/HTMLCollection length 面（~7 行）
- 89A 活虫模式挂账：**写点全谱审计必须跨全 shim 文件**（本刀 part04 第 4 例＝part03 单文件审计漏检实证）；shadowRoot 全谱已闭合（第 5/6/7/8 例，第 8 例＝复核轮自身漏检复盘勘误），**其余升级成员造后赋值形同法复核**（`.assignedSlots =`／`.host =` 等升级接口成员写点待扫）
- r3046 钉期望订正刀位 **已落库**（期望 true＋注释更新，单钉 1P/0F、全 crate 4397P/5F 零新增）；其余 5 既有红归因挂他刀域（xpath/event proto overlay/t8g iframe collection/treewalker/wc_m1_ce）
