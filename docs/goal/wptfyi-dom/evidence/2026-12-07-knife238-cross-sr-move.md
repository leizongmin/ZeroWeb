# 刀k238：跨 shadow root move 语义双缺口——handle 容器旧父 move-out 摘挂＋`_appendVariadic` sel 章子委派臂

- 日期：2026-12-07
- 刀面：`crates/engine/src/js_dom_shim/part04.js`（+31）＋`part05.js`（+18/−2）
- 判读 bin：`1050aa4e26597d047b35fc0b7508f045`（r1 构建＝arm B 电池重建字节恒等）
- 基线 bin（电池 arm A）：`5b63c8248a206e83d992298f5617718b`（干净 HEAD 95bef8ae8 stash 重建）
- 靶：wptfyi-dom label-for t11「Moving an input from one shadow root to another causes its .labels to be updated」

## 红相

k237 收编后 label-for 唯一残 F＝t11：`shadow_root_2.append(input)` 把 input 从 SR1 搬到 SR2 后，`.labels` 须从 `[label-input7-1]` 更新为 `[label-input7-2]`。

## 探针链定谳（probe 页判读后已删）

**zz-k238-probe1（face dump）**：t11 页的 SR face 是 **handle-proxy face**（`__zwHandle=__ds1/__ds2`，`_wrapHandle` 产物）——不是 k237 修的 DSR 视图 face（`_zwAttachDeclarativeSRView` 产物，静态 in-doc 模板宿主经 `host.shadowRoot` 暴露 handle face，setHTMLUnsafe 产物只暴露视图 face）。这解释了 k237 修 dom-mutation 而不触 t11：两 face 分叉。

**zz-k238-probe2（append vs appendChild vs body move differential）**：input 是 **sel 章子**（`__zwHandle=null sel=zwsh3:#h1|#input7`，s176 shadow-path selector 引擎权威）。两个缺口：

1. **`_appendVariadic` stringify 病**：R4200 sel-item 臂门是 `item.__zwSelector && item.__zwHandle`——handle 父＋sel 章子（`__zwHandle=null`）组合漏过，落文本分支 `__zw_create_text(String(item))` 产出 `[object HTMLInputElement]` 伪文本子，真身滞留旧父（FIXME(45-M3+) 早在案）。
2. **appendChild trap move-out 漏 handle 容器旧父**：move-out 块门是 `_mvOldSel &&`——旧父为 handle 容器（shadow root 无 sel 锚）时整块跳过＝JS ledger 不摘＋engine 无 Remove＋旧父 MO 不发 → 旧根 `_handleChildren` 残留已移子＝**双父态** → 旧 SR getElementById/RT/`.labels` 恒陈旧命中（probe2 dump `sr1kids` 残留实证）。

## 刀面

**part04.js（+31）**：appendChild trap move-out 块补 `else if (!_mvOldSel && _mvOldHandle && _handleChildren[_mvOldHandle])` 臂——
`_unrecordHandleChild`（R195 plain 子引用匹配 splice＋R140 live NL sync＋R91 反链对称清）＋`parentNode` 摘挂＋`_zwSelPendingParent` 清＋MO removed record（含 previousSibling/nextSibling）＋`__zw_remove(sel)` engine 摘除。engine 侧配对＝`Remove` find_by_selector→detach→`detached_stash.insert(selector, node)`，与 move-in `__zw_append_child_handle_sel`→stash 命中→NodeId 复用同键（45 号 M3，上方 sel 臂同款配对语义）；旧父无 sel 锚不影响——子自身章即键。

**part05.js（+18/−2）**：`_appendVariadic` 补 sel 章子委派臂（`item.__zwSelector && !item.__zwHandle && handle`）→ `_makeProxy(sel, handle).appendChild(item)` 委派 appendChild trap 全臂（R51 move-out＋R5240 dual-form 槽＋45 号 M3 engine wire＋MO/CE conn）。与 appendChild 单子语义恒等（spec append＝逐参 pre-insert，字符串参已在上游臂转换）；委派内已发 removed/added 记录，不入调用方 `added` 数组避免尾 `_mo_notify` 双发。FIXME(45-M3+) 收口（委派替代镜像，C3 块不复制）。

## 验证

### r1 逐页（bin `1050aa4e`，guard 逐页 600s）

| 页 | r7 基线 | k238 | 判读 |
|---|---|---|---|
| zz-k238-probe1 | — | Pass | 刀靶行为 `postLabels=label-input7-2` 直证 |
| zz-k238-probe2 | — | Fail（设计恒红 dump 探针） | dump 全相容：appendChild/append 两臂 pn=SR2、sr2kids=input7、sr1kids 摘净余模板空白文本；bodyAppend pn=BODY；labelsAfterBody=[] |
| label-for | 11P/1F | **12P/0F** | t11 F→P 恰 1:1 |
| label-descendant | 6P/16F | 6P/16F | 多重集字节恒等（基线族） |
| dom-mutation | 17P/0F | 17P/0F | 多重集字节恒等 |
| property-reflection | 8101P/0F | 8101P/0F | 多重集字节恒等 |

### 电池 A/B（串行，HEAD 冻结不 pull）

- arm A＝`5b63c824`（干净 HEAD stash 重建，35.85s）电池 9m04s＝17913P/222F/8T
- arm B＝`1050aa4e`（k238 重建 48s，**与 r1 bin 字节恒等**——发射 NOTE 断言未触发）电池 9m21s＝17359P/221F/8T
- **NEW（arm B 独有）恰 1 行**＝t11 P；**零 NEW F**。
- **GONE（arm A 独有）恰 556 行**＝t11 F 换位（1）＋gethtml.html P −555。
- 逐页计数差恰一页：`shadow-dom/declarative/gethtml.html` A=3396 B=2841；其余全部页恒等。

### gethtml −555 归因＝页预算截断深度浮动族（REG=0）

- 该页两臂同带 wholesale `Timeout` 标记（预算截断两臂都发生，深度不同）。
- **同 bin 非确定实证**：arm B bin（`1050aa4e`）背靠背两次 solo（串行，guard 900s）＝gethtml 3318 行 vs 2403 行（**±915**，远超电池两臂差 555）——同字节深度漂移直接实证。
- **基线间方差实证**（尾链执行体补充三方 solo，`/tmp/k238-solo-gethtml-{A,B}.log`＋`solo-base.log`）：k238 bin 2807P／旧 k237 bin（`d785b31d` 时代字节）2413P／干净 HEAD bin（`5b63c824` stash 重建）2690P——**两个无 k238 的基线 bin 彼此差 277 行**＝基线间方差直证；k238 bin 样本居三臂最高＝零减速签名。
- 同族在案：k237 电池同页 +169、k233 同页 −131。
- 机制面：两刀臂（handle 容器 move-out＋sel 子 append 委派）不在该页热路径（getHTML/setHTMLUnsafe 序列化往返＋模板解析，无 handle 容器 move 循环）。

### 判读纪律记档

- **基线 bin md5 跨轮失效**：ab.sh 预记 r7 bin `d785b31d` 断言失败（干净 HEAD 重建实产 `5b63c824`——target 链持历史 WIP 字节，doc-comment metadata 哈希族漂移；见 k237 r7 判读注记）。教训：**基线 bin md5 断言必须取同轮 stash 重建产物**，不能跨轮引用旧 bin 记载。
- 前席尾链收口（NOTICE `/tmp/k238-NOTICE.txt`）：ab.sh MISMATCH 退出后 stash 正确弹回（树完好）；ab2 rev2 弃重建、直接断言现行 bin 为基线复跑；r2 链按重复撤销；双席无撞号（刀号 k238 空闲）。

## census

+1（t11）→ **92,651，距 DC-3 ≥94,093 = 1,442**。电池绝对计数受 gethtml 浮动族污染不入 census（k233 挂账同域）。

## 挂账

- `_prependHandleVariadic` 同族 sel 章子 stringify 病（handle 父 prepend 面）——parked，无语料钉面。
- label-descendant 16F 基线族（k237 挂账沿承）。
- gethtml.html 页预算截断深度浮动族持续污染电池绝对计数（k233「红束消解前不重测绝对线」同域）。
