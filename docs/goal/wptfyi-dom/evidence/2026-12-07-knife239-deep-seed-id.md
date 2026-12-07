# 刀k239：setHTMLUnsafe 深层 id 挂账收口——document.gEBI 浅层后代盲（label-descendant 面 A）

- 日期：2026-12-07
- 刀面：`crates/engine/src/js_dom_shim/part05.js`（+53/−2，setHTMLUnsafe impl 深层 id 挂账＋A-DC2s2 teardown 对称臂）
- 判读 bin：`6103eac02aee16c830ae320fcef95663`
- 基线 bin：`5b63c8248a206e83d992298f5617718b`（`/tmp/k238-armA-bin` 保留 bin，md5 断言过）
- 靶：wptfyi-dom label-descendant t4 簇 14F（「Implicit <label> association should work with a custom element targeting …」×7 元素 ×2 形态）

## 红相

label-descendant.html 16F 分解（本轮探针链重新定谳）：

- **面 A（t4 簇 ×14）**：`test_container.setHTMLUnsafe('<label><fancy-element id="fancy"><template shadowrootmode=open …><input id="target">…')` 后 `document.getElementById('fancy')` 返回 null → `fancy.shadowRoot` TypeError。setHTMLUnsafe 产物嵌套在顶层元素（label）内的 **浅层后代 id** 对 document gEBI 盲。k237 时代在案后置注记（part05 impl 挂账循环「仅顶层：…深层 id 挂账后置」）。
- **面 B（t5/t6 ×2）**：静态 `fancy-input` 双宿主区（无 setHTMLUnsafe 参与），`.after()` 交换宿主次序后标签关联（first-only 选择）不跟随（`assert_equals: expected "" but got "fancy input inside label"`／`.labels` 数组未清空）。**独立机制**（标签关联的移动失效），本刀不触，另立刀面挂账。

## 探针链定谳（probe 页判读后已删）

- **probe1（四区 face dump）**：zoneC（t4 孪生，setHTMLUnsafe 嵌套 label）document gEBI 与 document querySelector 双 null 而 `htmlHas=true`（序列化在树）；k237 容器 querySelector 回退面 HIT（`cQFancy HIT sr=y`）＝DSR 视图已挂。zoneA/B/D（静态与顶层 setHTMLUnsafe）gEBI HIT。
- **probe2（毒化假说证伪）**：t4 式 setHTMLUnsafe 循环（同 id `fancy`/`target` ×7 连发）先行后，静态 t5/t6 孪生 gEBI 仍 HIT＝**批间毒化不存在**；`t4seed_fancy: null` 复证深 id 面。
- **probe3（整页拷贝双时点 dump）**：head 早期注册 promise_test 时点全部静态 id HIT（含 fancy-input5-1/6-1-outer/7-outer）＝静态注册面正常；且纠正一处误读——真页 t5/t6 失败消息为 `assert_equals`/`assert_array_equals`（**非 TypeError**，两跑逐字节恒等），此前把 TypeError 归到 t5/t6 属误读，TypeError 只属 t4×14。
- **probe4（SR 级面收口前钉）**：经 k237 容器回退取 fancy 代理：`srGEBI HIT`／`srQS HIT`／`pn=LABEL`／`docGEBI null`——t4 判据体全链（`gEBI('fancy') → .shadowRoot → getElementById('target')`）唯缺 document 级深 id 一环。

## 刀面

**挂账臂（impl 顶层循环）**：每顶层产物经 `childNodes` DFS 浅层后代（spec document tree 语义：影子树经 `.shadowRoot` 可达、template 元素 childNodes 恒空——DFS 天然不达＝语义自洽）；id 非空元素挂 `_zwSelPendingParent` 槽（无 sel/handle 身份产物同款，parentSel=容器＝R125 槽臂 in-doc 判定锚）＋`_zwPAIdAdd` by-id 索引。消费面＝part06 R125 pendingEarly（单候选 fast path 槽臂 `!sel && !handle && 槽`，`_r125AncestorRemoved` 对无身份代理即 false 不遮蔽）。window 具名访问深层面不接（k237 快路仅顶层形，语料未见深层钉面；t4 判据体只走 gEBI）。

**拆账对称臂（A-DC2s2 teardown）**：批深条目记条目 `deepIds`（`_zwRegisterFragEl` 条目新字段，本调用新立后落账）；teardown 既有顶层 `nodes` 循环旁增 `deepIds` 循环。不对称后果：同容器逐批同 id 重建形（t4 矩阵每例同 id 7 连发）留 stale 多候选，且 R4006 池门不代偿（旧深代理无祖先移除链可查）。

成本面：DFS 与既有 s118 SCRIPT 递归同形（纯 JS childNodes 本地视图读，无引擎桥往返，r6 热路径禁桥教训不触）；gethtml solo 复核（下）。

## 验证

### solo（guard 300-600s，串行）

| 页 | 基线 `5b63c824` | k239 `6103eac0` | 判读 |
|---|---|---|---|
| label-descendant | 6P/16F | **20P/2F** | t4×14 全翻绿恰 1:1；残 2F＝面 B（挂账） |
| zz-k239-probe4 | docGEBI null | **docGEBI HIT** | 刀靶直证（srGEBI/srQS/pn 全相容） |
| dom-mutation（reference-target/tentative） | 15P/0F | 15P/0F | 双 bin 配对恒等＝零回归 |
| label-for | 12P/0F | 12P/0F | 守绿（k238 r9 基线同） |
| property-reflection | 8101P/0F/T0 | 8087P/0F/T1 | solo 截断边界 wobble——电池域双臂 2701P/0F/T0 恒等＝非刀红（下节） |
| declarative/gethtml | 2690P 族（±900 浮动） | 3470P/0F/T1 | solo 史上最深样本＝零减速签名 |

### 电池 A/B（串行同轮：arm A＝`5b63c824`／arm B＝`6103eac0`，md5 断言过）

- 全语料 367 页，差异恰 4 页（python 逐页 P/F/T 表，wholesale Timeout 行入表）〔订正 2026-12-07：原记 166 系笔误——双臂日志重数均 367 唯一页，差异恰 4 页不变〕：

| 页 | arm A | arm B | 判读 |
|---|---|---|---|
| reference-target/tentative/label-descendant.html | 6P/16F/T0 | **20P/2F/T0** | t4×14 F→P 恰 1:1（刀靶）；残 2F＝面 B 双臂同 |
| reference-target/tentative/label-for.html | 11P/1F | 12P/0F | k238 已知增量（t11）恰 1:1 |
| zz-k239-probe3.html（探针页，电池域误入） | 6P/17F | 20P/3F | 同刀靶形态（dump 断言双臂恒红）；判读后已删 |
| declarative/gethtml.html | 3489P/T1 | 3467P/T1 | 页预算浮动族：双臂同带 wholesale T，ΔP −22 ≪ ±915 同 bin 方差（k238 在案）＋k239 solo 3470＝最深样本；零未解释 F |

- 总账：NEWIN 29＝14 label-desc＋1 label-for＋14 probe3；GONE 51＝14＋1＋14＋22 gethtml——**逐行闭环，零未解释行＝REG=0**。
- proprep（tentative 8101P 大页）电池域双臂 **2701P/0F/T0 恒等**（rev3 arm A 同值）＝solo 8087P/T1 定读 solo 截断边界 wobble 非刀红；per-batch DFS 成本分析：proprep 批形 host-div→template 空子＝每批 ~零新增挂账。
- 判读纪律：norm 行剥页路径（ab.sh norm()）不可按名归页（rev3 同坑）——逐页归因一律回原始电池日志。

### 判读纪律

- dom-mutation 17P/0F 记载属 k237 面另一路径（非 reference-target/tentative/dom-mutation.html）——本刀基线取保留 bin 同页配对（15P/0F 双侧恒等），不跨页外推。
- gethtml 深度指标同 bin run 间方差 ±900 量级在案（k238 证据），绝对计数只看 wholesale Timeout/零 P，增量归因 within-run 配对。

## census

+14（t4 簇）→ **92,665，距 DC-3 ≥94,093 = 1,428**。

## 挂账

- **面 B**：标签关联 first-only 选择不跟随 `.after()` 宿主移动（t5/t6 2F）——`.labels`/computed name 的移动失效面，静态区钉面已足（probe3 双时点 dump 排除 gEBI 参与）。
- gethtml.html 页预算截断深度浮动族持续污染电池绝对计数（k233/k238 同域沿承）。
- document.querySelector 深种子 id 面（k237 回退仅容器域；语料未见 document 域钉面）。
- innerHTML setter 侧深 id（`_r5356leaf` 门 face，语料未见钉面）。
