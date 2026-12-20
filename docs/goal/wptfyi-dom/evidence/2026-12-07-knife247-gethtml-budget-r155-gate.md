# 刀 k247：gethtml 页预算达标——R155 全扫资格门（四臂）

日期：2026-12-07　提交面：`crates/engine/src/js_dom_shim/part03.js`（+31，资格门①-④）＋ `part05.js` 零 diff　证据 bin：`7c87dba9`（g5＝提交面字节；对照面 g4 `517c086c`＝①-④＋候选池过滤⑤＋GC 清扫）

三席（本席 writer；zeroweb-3-75 / 5d / d8 核验席）稿合并终稿；k246c 账内锚、bin md5、wc A/B 判读数以本文件为准（此前的 3,685 锚为空闲 solo 读数、ebcb84ec 为被重建的旧仪器建，均作废）。

## 目标与结果

`shadow-dom/declarative/gethtml.html`（真总数 **6,908** 测试）在电池 ×1 预算（90s V8 script watchdog × `ZW_TIMEOUT_MULTIPLIER=1`）内从截断变为**完整跑完**：

| 面 | ×1 全页结果 | rc |
|---|---|---|
| 旧面（k246 电池基线 a2c0952f） | 3,685P + 1T 截断（空闲 solo）；电池语境 3,616P+1T（k246 账内锚） | 1 |
| 仅门①-③（1cab4b59） | 6,596P + 1T 截断（6,564 复跑） | 1 |
| ①-③＋清扫＋⑤（k5 兄弟脸，多建） | 6,133P + 1T（测量窗被并发 build 毒化，作废） | 1 |
| 门④＋候选池过滤＋清扫（g4 517c086c） | **6,908P + 0F + 0T 完整** | **0** |
| **提交面①-④（g5 7c87dba9）** | **6,908P + 0F + 0T 完整** | **0** |
| x10 预算对照（1cab4b59×10） | 6,908P + 0F + 0T | 0 |

g4 与 g5 全页日志逐字节恒等（尾部均至矩阵末测试）——**④ 落地后 GC 清扫与候选池过滤对该页冗余**，提交面收敛为最小门面。仅门①-③ turn ~94.5s（x10 真时长对照，超 90s 预算 4.5s）；④ 摘第二鲸后落回预算内。

电池贡献（k246 账内锚）3,616P+1T → 6,908P+0T ＝ **census +3,292P −1T**，strict 92,694 → **95,986 ≥ DC-3 校准线 94,093**（越线 +1,893；纯引擎性能刀，非计账口径变化）。页真总数 6,908 由 x10 轮独立确认。

## 根因链（探针逐级证伪定谳）

证伪梯（排除项）：GC 协作影注册表清扫（WeakRef 同步 turn 内不死，v2 全页 3,393P 无改善）；attr latest-wins journal 扫描（读 wire 0.019→0.010ms/op 平直）；引擎 wire（全部 `__zw_*` 计时 ≈ 页耗时 3%，0.033ms/op 级）——**膨胀 ≈97% 在 shim 侧 JS**。真鲸两支，同源 `_parentNodeFor`（part03 R155 段）的**父反向全扫**：

1. **R155 全扫**：handle-only 节点读 `.parentNode`（`_zwTrapGetBodyRef` 载体，spec 预插/预删祖先校验走读）且父反链 miss 时，全量扫 `_handleChildren` 注册表，O(注册表)/读。探针计账（`__zwR155Stats`）：jdet 相 3,300 扫＝2.25M 迭代 ≈847ms（整相）；每次 childList 簿记 bump `_zwParentLinkGen` 打翻 memo ⇒ 每 op 重扫。
2. **候选池构成放大**：声明式影根页每 `setHTMLUnsafe` 产一批影根/fragment 容器键滞留 `_handleChildren`（R52 只清 proxyCache '@h' 键），注册表线性涨 ⇒ 全扫迭代量随页进度涨。
3. **第二鲸（parse 文本柄）**：getHTML 序列化/预插校验对 parse 产物文本/注释柄做 `.parentNode` 读，每 op 一次全扫（jset 相 400 op＝400 扫 ×2.3k 迭代，页尾注册表线性涨）。

## 修复面（提交面＝part03 资格门①-④；part05 零 diff）

**part03 `_parentNodeFor`**（R155 段）：sweep 资格门（6 条件 4 类）：`_zwHandleCreateTag`（createElement 产物；入容器插入臂均写父反链，反链 miss ⇒ 静态证明不在任何容器）、`_fragmentHandles`（spec parentNode 恒 null）、`_shadowHandles`（树父是宿主）、`_textHandles`/`_commentHandles`/`_piHandles`（字符数据工厂产物，s433 约定全出生点补印）。miss 汇点与全扫 miss 一致（R51 fallback null）。clone/parse 元素产物经 `_wcRebuildAsHandle` 重建臂仍走 createElement 同册盖章；splitText handle 域走 doc.createTextNode＋标准插入臂（part01c/part04/part05/part06 出生点逐一核对）；漏册出生点保守保持全扫（只慢不错）。

**探明未纳入提交面**（独立行为变化，需独立 A/B 归因，挂账）：

- **候选池过滤**（⑤，part03）：sweep 循环跳过 `_shadowHandles`/`_fragmentHandles` **键**——其直子由插入臂写反链，sweep 能「找到」的只剩 remove 后未摘除的 stale 条目，返回 stale 父本身违反 spec。
- **影注册表 GC 协作清扫**（part05 +79）：影根 wrapper WeakRef 登记表＋`__zwShadowRegistrySweep`——④ 落地后 g4（带清扫＋⑤）与 g5（无）全页逐字节恒等＝对本刀目标冗余，回退；长会话影注册表滞留的内存卫生价值另议。

## wire 计时（zz-k247-wiretime 探针，仪器 bin 5093cbc3＝①-④＋dbg）

| 相 | 门前面 | 门后 | R155 计账门后 |
|---|---|---|---|
| T_fresh ×300 | 125.5ms | 127.4ms | 0 扫 |
| T_jdet ×1500 | 853.2ms | **204.8ms** | 3,300 扫/2.25M 迭代 → **0/0** |
| T_jset ×400 | 2,629.4ms | **942.1ms** | 400 扫 → **0**（④ 臂摘第二鲸） |
| T_infl ×100 | 161.3ms | **40.7ms** | 0 扫 |

## 判读与回归裁定

- **wc 电池 A/B**（armA＝k246c 旧面 `a2c0952f` fresh vs armC＝提交面 g5 `7c87dba9`，串行 test-guard 4G/8G/2400s）：armA **17,838P/179F/8T（367 页）** → armC **21,581P/179F/7T（368 页）**。**F 多重集 179 行逐行恒等、F 页集 92=92 SAME＝零 F 漂移**；F/T 页差唯一＝gethtml 1T→0T（治愈）；页集 GONE=0、NEW=1（zz-k247-bisect 探针 armA 未含）；ΔP +3,743 ＝ gethtml +3,733（3,175→6,908）＋ zz-k247 探针净 +10（两臂均在册，armA 102P/armC 112P，判读后删页）；>2% 全绿页漂移监视零输出。armA 与 k246 轮记录的 F −9 全部为 pre-knife 面 CE 反应族旧 F（inside-another 8F＋reaction-queue 1F，k246c 面已修），零意外漂移。
- **R155 钉面 dom 侧 solo 双臂**（TreeWalker-walking-outside-a-tree、Node-isConnected-shadow-dom、Event-dispatch-single-activation-behavior × {k246c, g5}）：三页全绿双臂恒等（1P/2P/132P，F=T=0，rc=0×6；22:55 运行席归属未定谳，旁证）——门对 R155 钉面零扰动（Event-dispatch-single-activation 即 part03:25943 注释锚定的 clone checkbox connected 面）。三页均为 **dom 语料页**，wc F 恒等不覆盖；dom 腿电池（下条）为权威复核面，75 席另约字节绑定 solo 对复验。
- **dom 腿电池**（k246c vs g5，testharness-dom 388 页，dom-base 22:54-23:06 / dom-g5 23:06-23:16）：dom-base 60,221P/3F/6T → dom-g5 **61,033P/3F/4T**。**F 页集 3=3 SAME＝零 F 漂移**；F/T 页差仅两增益：①`Event-dispatch-single-activation-behavior` 41P+1T（截断）→ **132P/0T 完跑**——R155 钉面电池语境权威确认（与 solo 双臂 132P/132P 一致）；②`interface-objects` 23P+1T→23P（既有整页 Timeout wobble 族，solo 不复现，非 REG）。ΔP +812 分布恰 3 页零负侧：钉面 +91＋Range-mutations 双页 +367/+354（storm 窗截断深度＋门同族顺风，双臂 T 恒等，抖动带语义，不入 census）。dom 腿置换 census Δ=0。
- 资格门各臂 miss 汇点＝全扫 miss 汇点（构造等价）；剩余风险＝漏册出生点假阳性跳过（保守方向是保持全扫，故只可能漏加速不可能错答案）。
- census：strict 92,694 ＋ gethtml 置换（k246 账内 3,616P+1T → 6,908P+0T ＝ +3,292P −1T）→ **95,986 ≥ 94,093（越线 +1,893）**；armA 带内 3,175 为并发污染窗截断下沿、空闲 solo 3,685 为上沿，census 按账内锚计。探针页（zz-k247-*，armC 112P）不计分，判读后删除。
- make test（共享跑＝ae 席发射 2150908，disk-guard 清空 target/ 后全量重建）：**4625P/29F rc=2＝既有红基线非本刀面**——js_dom_bridge 25F 经 stash 刀面 HEAD 对账逐名恒等（无门面树同 25F，ae 仲裁臂 /tmp/k247-arb-head.log 1822P/25F）；pipeline 4F 为 layout 面同类既有红（本刀仅 .js，引擎 shim 不涉 layout 测试路径）。**刀面零新增 F**；29F 另立挂账待独立根修轮（js_dom_bridge 桥测试族＋pipeline 族分头归因）。fmt 门（T58 前置）随 make test 通过＝本树格式绿。
- `cargo fmt --all -- --check`：pass（make test T58 前置 fmt 门覆盖，本刀仅 .js＋docs 无 .rs 变更面）。

## 过程教训（复用价值）

1. **探针语境证伪 ≠ 真页语境无效，反之亦然**：part05 GC 清扫在短 turn 探针页测不出功效（短 turn 分配压力不足以驱动 GC 收 WeakRef），一度被回退；真页 90s turn 分配压力驱动 GC，清扫确有摘除滞留影根容器之效——但④摘第二鲸后 g4 与 g5 全页逐字节恒等，清扫对目标页冗余。判「无效/必要」前先对齐探针与真页的 GC/时间语境。
2. **×1 边界抖动族**：页面 turn 贴 90s 预算时，不同构建的 ×1 结果在 6,100–6,814 间大幅抖动（JIT/GC 时相），单次截断/完成都不能定谳「快了/慢了」；终裁据 x10 真时长＋终字节 ×1 复跑双证。
3. **「rc=0 完跑假象」签名**：带清扫面曾产出 rc=0/无 Timeout/6,814P 的「完跑」——实为注册表删除改变页侧矩阵枚举（少生成 94 测试）。判读必须对 x10 真值锚点核页测试总数，不能只看 rc/Timeout。
4. **二分探针定鲸**：jset 相残余扫的句柄号 stride +5/单元＋五变体消去（无 template 也扫、纯元素/纯文本/仅影根不扫）⇒ 锁定「parse 深层文本柄缺反链＋预插校验 .parentNode 读」为第二鲸——比逐行读代码找读者快一个量级。
5. **双执行体收敛与归因**：context 断点后多续轮自发分头（g4/k5/g5 多面并行），靠 /tmp NOTICE（冻结字节＋勿再发射＋禁止清单）收敛到单一提交面；g4 构建窗曾吞入并发编辑致「④生效 vs 无仪器」不可分，终验以全页＋电池＋干净重建 bin 为准。并发互毒两跑（g5 首跑＋k5x10 rc=137）系本席按已核 cmdline 主动精确 -9（串行测量纪律），k5x10 log 完整可复跑，非环境悬案。

## 工件

- bins：**g5 `7c87dba9`（本刀终字节）**、k246c `a2c0952f`（旧面/电池基线）、k247-final `1cab4b59`（仅①-③）、k247r155 `5093cbc3`（①-④＋dbg 仪器）、g4 `517c086c`（④＋⑤＋清扫，全页对照）、k5（兄弟脸多建，不锚 md5）。
- 探针页（判读后删）：shadow-dom/declarative/zz-k247-{wiretime,micro,micro2,phase-probe,bisect}.html（语料 gitignored，不涉提交）。
- 脚本：/tmp/k247-battery-arm.sh、/tmp/k247-legchain.sh、/tmp/k247-judge.py、/tmp/k247-fullpage-g5.sh；A/B 日志 /tmp/k247-ab/{armA,armC,dom-base,dom-g5}.log、k246 锚 /tmp/k246-ab/wc-armC.log。
- learnings：docs/learnings/performance/2026-12/2026-12-07-probe-context-falsification-and-budget-boundary-variance.md（同提交）。
