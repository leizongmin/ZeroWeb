# s45/s46/s47 三钉漏斗缺口根因分析（刀主席席分析面，2026-12-03 04:2x）

地位：只读静态分析＋隔离 worktree 运行时探针（主 clone 树零污染，census armed 窗安全）。
喂 post-census 收敛刀立项（chair 已认领 k121b 复合臂刀＝qS('A B')＋qSA('#id')；三钉
收敛未认领，本档为立项基础）。

## 三钉红面（净 HEAD 基线批 4521/12，逐轮稳定）

| 钉 | 场景 | 红值 | 钉面诊断 |
|---|---|---|---|
| s45 | handle-form remove（apply 后跨代际）document 面查询 stale | after_qsa 2→1；rb_qsa_div 1→0 | after_id=true ⇒ 层2 漏斗不收 handle-form |
| s46 | sel-form 移挂后 remove document 面查询 stale | after_qsa 1→0 | R51c 消零门第 3 合取元（__zwHandle）对 sel-form 恒假 |
| s47 | 压实豁免条目寿命 | ex_qsa 2→1（**ex_qs 通过**） | ex_qs=false ⇒ 压实丢弃 _zwAppl45 条目 |

## 机器结构（part05.js/part06.js @ 317a5ca8d）

**记账侧**（`_zwHCLiveInvalidate` remove 路径）：
- 消零语义（R51c 热路径）：曾 pending-added ⇒ add+remove 对冲为零，**不入 removed 表**（:17905 `_wasPA` 门）。
- slice45 handle 门（:17814）：`_pa45 && __zwHandle && _zwPaGen45 !== curGen && _zwHandleInHostSnapshot(handle)` 翻转 `_pa45=false` → 入 removed 表＋`_zwAppl45` 压实豁免标。
- slice46 sel 门（:17829）：对称（`!__zwHandle && __zwSelector && 代际异 && _zwSelInHostSnapshot(sel)`），无 `_zwAppl45` 标（sel 条目压实天然豁免）。

**消费侧**（`_zwHitPendingRemoved` :17507）：hit 以 **sel 串**入漏斗。相 1＝`_zwPendingRemovedSels()`（removed 条目 `__zwSelector` 直比——handle-form 产物 `__zwSelector` trap 恒 null，从不进 sel 集）；相 2＝`__zw_handle_for_selector(sel)` 反查 → `_zwPendingRemovedHdls()` identity 核对。

**消费点形态分裂**：qS 单数入口（part06:1430 起）有 R100 identity 反查（R331 注记「单数入口已有反查，复数入口漏配」）；document QSA 臂（:8541-8555）消费 `__zw_query_all(q)` 返回的**裸 sel 串管道**，逐串过漏斗。

## 静态判定

1. **门的桥前提成立**：`__zw_contains` 由 `register_dom_callbacks` 注册（callbacks.rs:2476，读 dom_html 快照 live-aware 解析）——三钉 harness 均有完整桥面（identity 桥两件显式注册＋contains 随 register 自带）。s47 `ex_qs` **通过**＝'#dyn47' 反查链全通＝slice45 门**翻转成功**、d 已入 removed 表（handle 在案）、压实豁免未被撤。
2. **红面统一收敛到 QSA 臂**：s47 中同一条 removed 记录，qS('#dyn47') 相 2 反查命中（过滤成功），QSA('img') 相同记录未滤（got 2）——两消费面输入串形式不同。假说 H1：tag 形 host 查询（`__zw_query_all('img')`）返回的 sel 串（位置路径形？）与反查桥键（persistent 身份 sel，id 形态 '#dyn47'——s47 钉注记实测漏斗 dump 自证「parsed 条目 sel 为 id 形态非位置路径」）不配 ⇒ 相 2 反查 miss；相 1 对 handle-form 条目结构性 miss（无 `__zwSelector`）。
3. **s45 同构**：after_qs('#dyn45') 通过／after_qsa('img') 红——qs 面相 2 过滤成功、qsa 面同条目不滤。与 s47 完全同形。rb 臂（'#dyn45b' div 形）同面。
4. **s46 变体**：after_qs('img') 通过（红名单无此键）而 after_qsa('img') 红——单 img 文档两查询面同 sel 串源却一滤一不滤 ⇒ qS 与 QSA 消费点形态差异直接可见（qS identity 反查救回，QSA 裸串管道漏配）。sel 门翻转本身在案（after_qs 过滤成功需要 removed 记录存在）。
5. **三钉钉面诊断文本已过时**：均写于 slice45/46/47 落地前（「第 3 合取元恒假」「漏斗不收 handle-form」描述修前形态）；现行代码双门都在，红因下移到消费面形态配平。收敛刀应同步订正钉面诊断文本。

## 运行时探针（隔离 worktree /home/lei/work/zw3-k155bisect @ 317a5ca8d）

仪器（[zw44probe] 标记，随 worktree 复位丢弃）：`_zwHitPendingRemoved` 包装记 hit 串＋两相判定（FN[hit=>verdict]）；消零门逐条目记 handle/sel/pgen/cur/hsnap/ssnap/paIn/paOut（GATE[...]）；QSA 臂记原始命中 sel 串列表（QSA[q=... in=...]）；s45 钉断言消息带出 `__zw44Log` 全量。批：test-guard 包裹，anchor 私有 target，过滤 handle_form_remove_document_query_stale_s45。

判读预期：FN 行的 hit 串形态 vs GATE 行的 removed 键形态对账 ⇒ H1 定谳；hsnap 字段证门翻转；若 hit 串为位置路径形，收敛刀＝QSA 臂 consult 前置 identity 归一（复用 `_zwQueryWrapIdentity` 反查产物串或 `__zw_selector_for_handle` 正置归一）或漏斗增相 3（位置串→宿主节点→handle 反推）。

## 刀形草案（探针定谳后细化）

最小面：漏斗入口归一——`_zwHitPendingRemoved` 收到 hit 串后，先经 identity 归一（qS 单数入口同款 R100 反查），使 QSA 臂与 qS 臂消费同一身份形态；或在 QSA 臂 map `_zwQueryWrapIdentity` 后以 wrapper 的 `__zwSelector`/`__zwHandle` 做漏斗入参。风险面：`_elKeyOf` 未定义缺陷（part45 钉注记申报的相邻既有缺陷——R161 pending-tag 回退 dedup 恒死）在同一消费区，刀面须避开或一并核。

## 探针判读（定谳，2026-12-03 04:3x）

worktree @ 317a5ca8d 仪器批（/tmp/zw44-probe-s45.log，PROBE-EXIT=101＝钉红时 dump 随断言带出）：

```
GATE[__n1 pgen=0 cur=0 paIn=true paOut=true]      ← e2 同 turn 对冲，消零保持 ✓
QSA[q=img in=#keep45]                              ← pre 观测：host 1 命中＋pending 合并 d → 2 ✓
GATE[__n0 paIn=false paOut=false]                  ← d remove：不在 PA set，直入 removed 表 ✓ 记账成功
FN[#dyn45=>true]                                   ← after_qs：漏斗相 2 反查过滤 ✓
QSA[q=img in=#keep45,#dyn45]                       ← after_qsa：host 返回 **id 形态 sel**（H1 位置路径说证伪）
FN[#keep45=>false] || FN[#dyn45=>true]             ← 漏斗正确滤掉 host #dyn45 ✓
GATE[__n2 paIn=false paOut=false]                  ← e3（dyn45b）remove：同 d，记账成功 ✓
QSA[q=div in=div] || FN[div=>true]                 ← rb 观测：host 'div' 命中也被漏斗正确滤掉 ✓
```

**定谳**：漏斗与记账两侧全部正确工作；红值第二来源＝漏斗之后的 **R161 pending-added
合并**——`_zwHCDeadSet` 墓碑只标同 turn 对冲条目（`_wasPA` 真才打标，:17856），apply 后
跨代际真移除条目**设计上不打印记**（slice45/46 门注记：走 removed 表语义）；R161 顶层数组
扫无 in-doc 门（:8583 注记自述）＋`_elKeyOf` dedup 恒死（ReferenceError 被吞，键域
`'s'+i` 恒不匹配）→ d/e3（仍在 `_zwPendingAdded` 数组占位）被重新并回 out161。
计数算术闭合：after_qsa＝漏斗后 host(#keep45)＋合并复活(d)＝2（want 1）；rb_qsa_div＝
host('div') 已滤＋合并复活(e3)＝1（want 0）；gen2 E2 清表＋apply 落快照 → 复活源消失 →
want 值全过 ✓。

**三钉统一根因**＝R161 QSA tag 臂 pending 合并无 removed 表身份剔除。s46（sel-form，
R379 保留 PA 条目）、s47（handle-form 同 s45 形）同构；钉面诊断文本（「漏斗不收
handle-form」「消零门第 3 合取元恒假」「压实丢弃豁免条目」）均描述修前形态，随刀订正。

## 收敛刀面（k127.3，认领见 /tmp/zw44-NOTICE；已落库 dae214bc1，push 6001cd144..dae214bc1）

part06.js R161 臂两处：
1. 顶层数组扫（:8585 墓碑跳过后）：`typeof _zwPRSet === 'function' && _zwPRSet().has(pn161)` 身份直查 continue——removed 与 pending-added 语义互斥，O(1)/条目。
2. deep 扫合并循环（`_r161dn`）：同门（防御对称；deep 扫 root 有 in-doc 门结构性已挡，此为 belt-and-suspenders）。

不动：`_elKeyOf` 缺陷（相邻既有，另案）；复合/class 归并臂（有 in-doc 门，结构性免疫）；
chair 认领的 k121b 复合臂刀域。预期套件稳态 8 稳定红 → 5。

## s46 残面 A/B 判别（solo 三抽双臂，2026-12-03 05:0x）

本刀（R161 两处 `_zwPRSet().has()` 剔除）落 worktree 后 s46 solo 只剩 after_qs 红
（/tmp/k1273-s46-postfix-solo{1,2,3}.txt：3/3 仅 `__r46_after_qs` 红，after_qsa 翻绿）。
残面归因需判别「本刀引致 vs 既有缺口」——修前基线 317a5ca8d solo 三抽
（/tmp/k1273-s46-prefix-soloB{1,2,3}.txt）：**3/3 双面红**（after_qsa got 1 ＋
after_qs got false）。

**定谳**：after_qs 红独立存在于修前 solo 语境＝**既有缺口非本刀引致**；本刀对
after_qsa 的翻绿保留。原全量批「仅 after_qsa 红、after_qs 过」是**批语境形态**
（并行线程局部回调表/调度语境差异），solo 为钉判读权威语境（battery-vs-solo
双语境先例：custody 判读只认 solo）。

残面机制假说（未仪器证实，另案挂账）：qS 单数入口 host 命中串形式与 removed
sel 键不配——探针 FN[#dyn45=>true] 证 QSA 面相 1 直比命中；qS 面（part06
:7824-7908）host hit 经全查列重扫后进入漏斗的串若非 `#dyn45` 形（如 tag/复合
形），相 1 直比 miss 且相 2 需 handle（el 无）→ 不滤 → `qS('#dyn47')!==null`。
收敛刀域＝qS 漏斗入参 identity/sel 归一（低险面：仅漏斗输入侧，不动消费路径），
需先探针证实 qS hit 串形式。

## 全量回归批（dae214bc1，/tmp/k1273-fullsuite.txt）

4528 passed / **6 failed**（基线批 @ a34c99238＝4521/12F）→ ΔF=-6，**NEW-RED=0**
（LC_ALL=C comm 双侧对账）。翻绿归属：

- 本刀（solo 钉批已证）：`handle_form_remove_document_query_stale_s45`、
  `compaction_exemption_appl45_generation_lifecycle_s47`
- 基线锚后已推修复（e54e559c7 刀127.2 深层扫回落臂／704e01af4 h39 handle 负缓存，
  基线批早于两者故计入 ΔF）：`m3s1_src_set_sync_view_unchanged_then_trusted_load`、
  `m3s1_srcdoc_attr_change_matures_with_trusted_load`、
  `m3s4_parent_back_falls_back_to_frame_local_history`、
  `named_access_dead_handle_proxy_entry_boundary_s42`

残面红集：`sel_form_move_apply_remove_document_query_stale_s46`（批内红面＝仅
after_qs，批/solo 两语境一致）＋既有 5 稳定红（r138/t54/r41/r2979/wc_m1，非本域）。
套件稳态 12F → 6F；s46 残面刀（k127.4，qS 漏斗输入归一）为本域下一刀。

## k127.4（s46 残面收敛，已落库 4fbdf5b01）

「qS 漏斗输入归一」假说被仪器探针证伪——真机制与 R161 镜像同构。探针
（worktree @ dae214bc1 仪器批，漏斗入口＋sels memo dump 经 s46 钉 assert 带出）：

```
SELS=[#mv46]                          ← removed 表在案（记账 ✓，id 形键）
FN[in=#mv46 p1=1] ×3                  ← 漏斗全正确：host 命中＋全查列重扫候选均滤掉
__r46_after_qs: want "true", got "false" ← 红值来源＝**不经漏斗的返回路径**
```

代码级定位：qS 单数入口 host miss 后的 **R145 per-tag 索引臂**（part06 :7891-7902）
与**深层扫臂**（:7905-7908，刀127.2 补的嵌套命中面）把 removed 条目从 pending 占位
返回，无 removed 表剔除——与刀127.3 已修的 R161 QSA 臂完全同构的镜像缺口。
修法同门：索引 forEach 候选与 deep find 谓词各加 `_zwPRSet().has()` 身份直查。

验证链：worktree solo s46 ok；worktree 全套件 4529/**5F**（k127.3 后 6F→5F，s46
翻绿；残集＝既有 5 稳定红非本域）；落库字节复跑全量 4fbdf5b01＝4529/**5F**
（32.43s，与 worktree 验证逐位一致——r41/r2979/wc_m1 可见＋r138/t54 共 5）。
「批语境仅 after_qsa 红」形态定谳＝并行上下文掩盖 after_qs 红面，双语境红值同源。

**本域三钉＋残面全收敛**：s45/s46/s47 全绿，套件 12F→5F（ΔF=-7 全为本域＋基线锚
后已推修复），NEW-RED=0。挂账相邻面：`_zwPendingAddedById` 直查臂（qS '#id' 形
:7868）与 gEBI 面的 removed 剔除无红驱动（s45/s47 id 面断言过），不扩刀；k121b
复合臂刀（chair 认领）不受影响。

## 附：基线锚点核实

worktree reflog 定谳：d5bb9076f →（HEAD@{2}）a34c99238 → 基线批（/tmp/k127-clean-head-fullsuite.txt，03:54）→（HEAD@{1}）d5bb9076f 复位。证据档「净 HEAD 基线 @ a34c99238」写法与 reflog 序一致，账面无误。
