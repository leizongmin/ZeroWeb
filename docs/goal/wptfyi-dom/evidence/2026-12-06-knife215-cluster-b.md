# 刀k215：custom-elements/reactions 簇 B 收编（attributeChanged 非直接路径 9F）

日期：2026-12-06。基线：k214 推送后 origin/main `907ea2326`，census 92,478（距 DC-3 线 94,093 差 1,615），电池 round-2 基线 17770P/318F∪T（Timeout 10）。

## 探针归因（下刀前，五面全探针定谳）

五 corpus 页 F 面 9 键（`/tmp/k215-baseline-5p-f.txt`，k214 round-2 基线 F∪T 提取）逐面归因：

| 面 | 根因 | 修法 |
|---|---|---|
| DOMStringMap ×1（同值 set） | `_ce_dispatchAttrChange`（part03:18835）同值 gate `o===nv && null态恒等` 吞派发——DOM spec「set an attribute value」变更步无条件入队，值恒等不豁免 | gate 收窄仅 absent→absent 吞；set 语义调用点传入新值恒非 null，gate 自放行（**无需逐点加 force**——设计期 7 处 force 加点经调用点字节复核全砍） |
| DOMTokenList ×3（stringifier 三面） | `el.classList = 'x'` 经 PutForwards（k105）进 DOMTokenList proxy set trap（part03 `_r374` set 臂）——只写属性＋MO notify，零 CE 派发 | set trap 补刀117e write() 形：`_ceEntryFor`/`_ce_attrValue` 捕 entry/old → 写属性 → R122 实例层同步（先于派发，k117e 序）→ dispatch(force=true) |
| HTMLElement popover ×2 | part04 popover setter handle 臂直写 `__zw_set_attr_handle` 不置 moAttr → 汇流点（part05 `if (moAttr)`）零派发（sel 臂有 moAttr 故 sel 形不红） | handle 臂（remove/set 两分支）补 `moAttr = 'popover'`——set trap 头 `_ceSetEntry/_ceSetAttr/_ceSetOld` 通用捕获已在（`_zwCeReflectionAttr` 映射 popover→popover 在案） |
| Animation ×2（commitStyles） | `_applyEndState(true)` 经 `__zw_set_style_handle` 声明通道写 style 属性串＋MO notify，零 CE 派发 | commitStyles 内 apply 前捕 entry/old，apply 后读回新值派发（无 force——两面值非 null；未写属性时 old/new 双 null 经新 gate 自吞，第三面非 observed 对照不受扰） |
| Element outerHTML ×1（崩面） | 二次 `container.firstChild.outerHTML`：firstChild 已是 CE wrapper（无 sel/handle）→ MEl `_zwOuterHTMLSet` 首臂 `parent.childNodes.splice` 作用于 R140 live proxy（get trap 回落 Array.prototype.splice 可达，deleteProperty 对 canonical 索引返 false）→ V8 内部 Delete 硬抛 TypeError | 首臂 gate 加 `Array.isArray(parent.childNodes)`；崩例落 `__zwHandle` bucket 臂走 `_handleChildren` 真数组 splice＋共享尾 `__zwCeAttachForAdded`（升级派发＋连接）——corpus 期望 constructed→attributeChanged→connected 序可达 |

探针页（gitignored 语料留盘同 k198 惯例，不入库）：
- `custom-elements/zz-k215-attrib.html` 七面（A 世界形态＋B 同值＋C classList＋D popover＋E commitStyles＋F outerHTML＋G innerHTML 对照）——终态 **7P/0F**。A 面初版断言旧假说（own-data world）红＝探针归因反证自身，订正为 proto accessor 断言（classList 在 Element.prototype，spec Element mixin）。
- `custom-elements/zz-k215-crash.html` 四面（H 逐字复刻 helper 崩形＋I/J 隔离＋K descriptor 形态）——终态 **4P/0F**（H 面修复前 TypeError 崩，修复后全绿）。

## 刀面字节

5 处编辑（2 文件）：
- `part03.js` ①attr gate 收窄（18835 邻域，删死变量 o/nv）②outerHTML 首臂 Array.isArray gate ③classList set trap CE 派发 ④commitStyles CE 派发
- `part04.js` ⑤popover handle 臂 moAttr 两分支

验证链：34 part canonical 序拼接 `node --check` PASS（12,337,206 B）→ `cargo build --release --bin zero-wpt-runner` 显式重建（37.61s）→ bin 刀面特征串 5/5 grep HIT（`grep -aF`——不带 `-a` 对 bin 静默假阴，wptlog-grep-binary 假绿同族）。

## solo 验证（guard 包裹每文件单独调用）

七页全绿：
- Animation **3P/0F**、DOMStringMap **8P/0F**、DOMTokenList **19P/0F**、Element **50P/0F**、HTMLElement **22P/0F**——9 键 GONE 全翻，页内零红。
- 探针 attrib 7P/0F＋crash 4P/0F。

## 电池判读（两轮纪律）

### round-1（bin md5 `c92a28d8`，9.2 min EXIT=0）

**18190P / 309F / 11T**（F∪T 320；基线 k214 round-2＝17770P/318F/10T，F∪T 328）：

- **GONE=9 恰刀面键**（comm 字节级，五页九键与 `/tmp/k215-baseline-5p-f.txt` 全等）。
- **NEWIN=1**：`Timeout shadow-dom/reference-target/tentative/property-reflection-idl-setters.html`（整页）——solo 仲裁 **2910P/0F/0T** rc=0＝电池窗负载伪象（k210/k214 `property-reflection-imperative-setup` 同数字同族先例）。Timeout 10→11 同键。
- **ΔP +420 页级闭合**：gethtml.html **+432**（截断 wobble 族，k212 −560/k213 +16/k214 −191 同族摆动）＋刀面 **+9**（DOMTokenList 3/HTMLElement 2/Animation 2/Element 1/DOMStringMap 1）＋zz-k215 探针页 **+11**（7+4，基线电池不存在的新页，全绿）＋idl-setters **−32**（整页 Timeout 同 NEWIN 键）＝**+432+9+11−32=+420** 精确闭合。

**round-1 零真 REG**。

### round-2 终判（同 bin md5 `c92a28d8`，8.2 min RC=2＝F 集在案常态）

**18686P / 309F / 10T**（F∪T 319）：

- **GONE=9 恰刀面键**（comm 字节级全等 `/tmp/k215-baseline-5p-f.txt`）· **NEWIN=0 字节级**（comm 空）· **Timeout 10=10 同数**（idl-setters 本轮未超时——round-1 的 +1T 为 wobble 单轮不重现）。
- r1↔r2 F∪T comm 唯一差＝idl-setters Timeout 键（r1 独有）。
- **ΔP +916 页级精确闭合**：gethtml.html **+896**（2804→3700，截断 wobble 族大摆，k212 −560 同族）＋刀面 **+9**＋探针页 **+11**＝**+916** ✓（零负项）。

## 判读门生效记录

两轮电池均零真 REG：round-1 唯一 NEWIN（整页 Timeout）solo 仲裁伪象定谳；round-2 键级全等确认。本刀未捕获任何需修复的回归面（与 k214 round-1 捕获真 REG 后修复再 round-2 收口的形态不同——本轮一轮干净、二轮钉死）。

## census

92,478＋9→**92,487**（corpus-only；zz 探针页不入 census），距 DC-3 线 94,093 差 **1,606**。

终判锚：bin md5 `c92a28d8ac3c76545c0a22d6147f667a`（两轮同 bin）；part03/part04 md5 锚见提交。
