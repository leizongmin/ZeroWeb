# 刀k240：标签关联移动跟随收口——insertAdjacent 漏斗 sel 项 R182 对齐＋隐式臂 RT-only 影入（label-descendant 面 B）

- 日期：2026-12-07
- 刀面：`crates/engine/src/js_dom_shim/part05.js`（`_insertAdjacentVariadic` sel 项臂：beforebegin/afterend 位型真插入父槽＋桶键＋afterend viable-next 锚）＋ `crates/engine/src/js_dom_shim/part03.js`（`_zwK237FirstLabelableDescendant` 撤自由 SR 下行）
- 判读 bin：`83ccb46cccf5b7525979687fd43fd7c6`
- 基线 bin：`d5f2f317f738fa4aa3372ff9763acd74`（k239 源态 stash 重建——stash 回退两刀面文件后同轮重编，功能锚 label-descendant 20P/2F 复验过；与晨间 `6103eac0` md5 失配＝在案 metadata 漂移形，源态恒等）
- 靶：label-descendant t5/t6 残 2F（k239 后挂账面 B——`.after()` 宿主交换后 first-only 标签关联不跟随）

## 红相分解（probe 双页定谳，判读后已删）

- **probe1（双时点行为面）**：t6 复刻页 swap 后 setTimeout(50) 时点 `r1.labels=[]/r2.labels=[label6]` 断言全过＝**关联移动在 apply 落地后自愈**＝纯同步窗面（非关联算法面）。
- **probe2（恒红 dump 壳四时点，k239 判读纪律：Pass 行丢消息）**：
  - T2 sync（`.after()` 后同步读，基线 bin）：`label6.childNodes` 序恒旧（o1 仍在 o2 前）→ `_zwK237LabelsOf` 序消费 stale ＝ `.labels` 与 `get_computed_label` 双消费面同红（t5 expected "" got 文本／t6 `.labels` 未清）；**附证**：`o1._zwSelPendingParent.slot{ps=#fancy-input6-2}` ＝ 槽 parentSel 落**上下文 sel**（真父是 label6）→ `o1.parentNode` 同步窗误报 `fancy-input6-2`。
  - T3/T4（setTimeout 后）：序与 labels 全部自愈＝宿主 apply 落地基态正确。
- 根因一（part05）：漏斗 `_insertAdjacentVariadic` R4200 sel 项臂 beforebegin/afterend 位型 `parentSel/桶键=上下文 sel`——同父移动形 overlay 合并读不到条目（真父视图 `link.parentSel !== sel` 早退）＝旧位不摘不重排。R182（insertAdjacentElement sel 子臂，part04:15446）同形早已收口（真父解析＋锚＋old/new 桶记账），漏斗是漏网通道。
- 根因二（part03）：t6 换位步修复后 fail 点前移至「`fancy_input2.referenceTarget=null` 回落步」——隐式臂 walk **自由 SR 下行**（`_k236SrOf/shadowRoot → visit(sr)`）使 RT=null 拆链后仍从 o2 影树内直捞 real-input6-2（树序恒先于 o1 链）＝reference-target 语义反形（影边界只沿 RT 链穿越）。t4 簇/t1-t3 等既有绿面 RT 链完整，walk 改形无判别面（RT 臂命中同一元素）＝零回退预期。

## 刀面

1. **part05 漏斗 sel 项臂**（R182 语义对齐）：beforebegin/afterend 位型真插入父＝上下文 `parentNode`（写前读 `_makeProxy(sel, null).parentNode.__zwSelector`，不可解析回落旧值＝零 REG）；槽 `parentSel` 随真父；桶键（尾叫 `_zwHCLiveInvalidate`/`_zwHCTreeOrderSync`）随真父。afterend 批锚反向链：items 已反序（插入序）＝批首项（末插）树序后继＝viable-next（上下文之后首个不在参数集的兄弟，R117 spec 模型，arg-skip 扫描），其余项后继＝前一插入项；旧 `_r4600nxtFor` 正向链只对未反序位型（beforeend/beforebegin）成立，beforebegin 链末项本尊锚本对仅随父修正；afterbegin/beforeend 上下文即父零变化。多批 afterend 旧正向链倒挂为在案预存形，本刀不扩（挂账）。
2. **part03 隐式臂 RT-only 影入**：撤 `_zwK237FirstLabelableDescendant` 自由 SR 下行块——影树内容只经 RT 链（`visit(r)` 逐层）可达；RT=null 宿主跳过影树续扫兄弟＝spec「树序下一候选」。影含 **label 枚举**走查（`_zwK237WalkShadowIncl`）与 `label.control` 反射面（k237 注④）不动。

## 验证

### solo（guard 300s，串行，bin `83ccb46c`）

| 页 | k239 基线 `d5f2f317` | k240 `83ccb46c` | 判读 |
|---|---|---|---|
| label-descendant | 20P/2F | **22P/0F** | t5+t6 全翻绿＝页首次全绿（k238 基线 6P/16F 起） |
| label-for | 12P/0F | 12P/0F | 守绿 |
| dom-mutation（tentative） | 15P/0F | 15P/0F | 守绿 |
| zz-k240-probe1 | PASS（终断言过） | PASS | 行为面复证 |

probe2 T2 dump（k240 bin 证据绑定）：`order=#text|#text|o2|o1|#text`＋`r1.lb=0 r2.lb=1@same`＋`slot{ps=#label6,ns=#text}`＋`o1pn=label6`＝同步窗全对（槽父/锚/序/labels 四面）；残 `qs=o1`（querySelector host 视图同步窗 stale，T3 apply 后自愈）＝独立消费面挂账不扩。

### 电池 A/B（串行同轮：arm A＝`d5f2f317`／arm B＝`83ccb46c`，md5 断言过）

- 全语料 363 页（python 逐页 P/F/T 表），差异恰 3 页：

| 页 | arm A | arm B | 判读 |
|---|---|---|---|
| reference-target/tentative/label-descendant.html | 20P/2F | **22P/0F** | t5+t6 翻绿恰 1:1（刀靶）；GONE 2 行＝恰 t5/t6 两 F 行 |
| declarative/gethtml.html | 2768P/T1 | 3609P/T1 | 页预算浮动族（±915 同 bin 方差在案，k233/238/239 同域）：ΔP+841 全 Pass、零新 F/T＝截断深度样本，非刀信号 |
| declarative/declarative-shadow-dom-opt-in.html | 91P/1F/T1 | 110P/5F/T1 | 截断深度伪影：arm A 预算截浅（92 子测即断）；整页稳定 F 面＝5 名，k239 电池双臂（`5b63c824`/`6103eac0`，零 k240 字节）全深度跑同页均 110P/5F 逐名恒等（DOMParser/document.write/iframe×2/canvas）＝页固有，非刀 REG |

- 总账：NEWIN 866＝841 gethtml P＋19 opt-in P＋4 opt-in F（截断伪影）＋2 label-desc P；GONE 2＝label-desc t5/t6 两 F——**逐行闭环，零未解释行＝REG=0**。
- 判读纪律复训：电池日志 grep 静默零输出＝binary 误判（LC_ALL=C grep -a 才取到 opt-in 页）——跨 run F 集对账一律 grep -a。

## census

+2（t5 computed name＋t6 .labels）→ **92,667，距 DC-3 ≥94,093 = 1,426**。

## 挂账

- 多项 `.after()` 漏斗同步窗批内序（旧 `_r4600nxtFor` 反序位型正向链倒挂在案）——本刀单批首项锚已收 viable-next，多批倒挂不扩。
- querySelector/document 域 host 视图同步窗 stale（probe2 T2 `qs=o1`，apply 后自愈）——与 `.labels` 消费链无关，独立面。
- probe2 派生：`children` 活集合 T2 已随桶键修正同步翻（k239 轮 T3/T4 stale 面同源愈合）。
- gethtml.html 页预算截断深度浮动族持续污染电池绝对计数（k233/k238/k239 同域沿承）。
