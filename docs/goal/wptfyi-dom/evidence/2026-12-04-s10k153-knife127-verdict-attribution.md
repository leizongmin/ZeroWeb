# s10k153 · 刀127 验证收账与归因定谳（2026-12-04）

刀127（`1652b59f1`，pending 变异簿记 O(E) 四鲸修复）s10k152 轮遗留三挂账本轮全部收口：
①腿面 A/B（anchor 域复跑）；②census 口径勘误（上轮预算式错误前提）；③组合窗新红归因（两簇 +146F 定谳）。

## 1. 验证发射与窗位

- 静门链 `/tmp/k129b-chain.sh`（v2 load-only 门：`/proc/loadavg` <8 连续 10min；v1 pgrep 门被兄弟流单线程电池持续命中改废）。六腿串行，bin md5 断言 `b0f96beeca44d00f2abb8cf75d05a71c`（HEAD `7eee907c0` 组合态＝刀127+145-148+k129）。
- anchor 域三腿：worktree `/home/lei/work/zw3-k127anchor` @ `fbcd5e546`（无刀127/k129/145-148），bin `8620f050ccc3f00c715c9c3597e1c794`。
- 分刀 solo：worktree `/home/lei/work/zw3-k1652` @ `1652b59f1`（刀127 终态、无 k129/145-148），bin `32cd64f03353e2fd58250963b559ad0e`。
- 放大跑：`ZW_TIMEOUT_MULTIPLIER` ×8/×16/×28（`/tmp/k129c-amplified.sh` 等），test-guard 内存/墙钟守卫全程。

## 2. 双页放大满收（三家全票精确命中）

| 页 | 页预算内（60s） | ×8（480s） | ×16（960s） | ×28（2600s 窗） | Chrome 全票 |
|---|---|---|---|---|---|
| Range-mutations-dataChange | 593P＋页级 T | 1,570P/0F rc=1（窗杀） | 2,157P/0F rc=1（窗杀） | **2,808P/0F rc=0 完跑** | 2,808 |
| Range-mutations-replaceData | 594P＋页级 T | **1,146P/0F rc=0 完跑**（375s） | — | — | 1,146 |

页内速率随进度衰减（setup 簿记 O(E) 残留）：×8 3.3 测/s → ×16 2.2 测/s → 全页 2,808 需 ~1,400s。dataChange ×20 首射被 test-guard 1500s 窗 SIGKILL 零日志（runner 输出全缓冲），改 ×16/2400s、×28/2600s 让页自然退出后可读。**刀127 前双页卡死形态（pending:1 停摆、60s 报 782/783 即死）→ 刀127 后页可跑完但预算内速率下降，放大预算满收**。

## 3. 腿面对账（anchor vs 当前 HEAD，双侧剥 zz 探针）

| 腿 | anchor（fbcd5e546） | 当前（7eee907c0） | Δ |
|---|---|---|---|
| dom（剥 zz） | 60,381P/8F/3T | 59,989P/22F/3T | **P −392＝双页 −378（1,565→1,187）＋idlharness −14**；F +14 |
| domparsing | 1,429P/116F | 1,297P/248F | **P −132＝positional 三页 545→413**；F +132 |
| domxpath | 1,150P/0F | 1,150P/0F | 恒等 |
| san | 773P/5F | 773P/5F | 恒等 |
| tt | 2,370P/16F/18T | 2,370P/16F/18T | 恒等 |

zz-k127-* 七探针页已删（gitignored）。本轮 dom 腿含探针 4,269P/57F/8T（腿发射时语料未删），剥除后对账闭合无余项。anchor 跑时探针页尚不在语料（zzP=0）。

dom F 总账：cur 79F＝keypress 1＋idlharness 21＋**zz 57（探针自带非回归）**；剥 zz 22F＝keypress 1＋any 11＋window 10。
anchor F=8＝keypress 1＋any 4＋window 3。
`dom/interface-objects.html` 整页 Timeout（cur 有 anchor 无）＝既有 wobble 第 9 例：签名 `pending:0/phase:3/tests:23`，23P 两侧恒等零产出损失，solo 必不复现（历史 tally ~13% 基线），非 REG。

## 4. 归因定谳：两簇新红全部为刀127 窗引入，k129/145-148 零贡献

### idlharness 簇（+14F）

- anchor any 753P/4F → cur 746P/11F；window 1957P/3F → cur 1950P/10F。**产出行数守恒（757/1960 两侧恒等）纯 Pass→Fail 同键换形，零 healed 键**。
- 换形键 7 个：CustomEvent/AbortSignal/Document/DocumentType/Attr/CharacterData/StaticRange「existence and properties of interface object」（window 侧另含 Document @@unscopables 1）。
- 断言形态：`assert_equals: prototype of Attr is not Node expected function got …`（接口继承链断言）。
- **k1652 分刀 solo：any 11F / window 10F 与 cur 逐键恒等（comm diff=0）**——k129 裸调包装臂（got 文本展示其源码）与刀145-148 exclude 刀均不在 k1652 内，仍全红。

### positional 簇（+132F，三页）

- anchor 三页全绿 545P/0F（positional-methods 348＋with-parser-options 160＋with-trusted-types 37）→ cur 413P/132F（96+30+6）。
- 断言形态：`Position check: Element.beforeHTML (template.content)  expected "html;" but got "ref;"`——位置标记落点错位（template.content 的位置方法产物序列变）。
- **k1652 主页 solo 96F 与 cur 同页 96F 逐键恒等（diff=0）**。

### 结论

初步主嫌假说（k129 接口对象包装臂／刀148 part05 innerHTML 面）**双双证伪**：新红在刀127 终态（k1652）已全在。归因粒度到「刀127 窗」（单 commit 多站改动：adjR/adjI 簿记、_zwPendingAdded 印记、gEBI 快道、content_rev/instance_id 键域重定义、k127.1 innerHTML 物化补登＋R5331 爬升门），机制级归因（具体哪一刀面）未定位，修复刀位需先内部探针二分。**无需向 html 流移交**。

## 5. census 口径重账（s10k152 预算式作废）

- 上轮预算式 `90,848+2,808+1,146=94,802` 前提错误：**基数 90,848 已含双页页预算内部分产出 1,565**（anchor 实证 782/783；s10k151 dom 腿 60,229P/3T 内），上轮按「Timeout 计 0」又加满收＝重复计 1,565。「越线 −709」结论作废。
- **严格轨**（页预算内实测，双页按 593/594 计）：90,848 − 378 − 14 − 132＝**90,324，距 ≥94,093 缺 3,769**。
- **放大轨**（双页按 ×28/×8 满收 2,808/1,146 替换旧账）：90,848 − 1,565 + 3,954 − 14 − 132＝**93,091，缺 1,002**。
- 放大轨计 census 属口径变更（`ZW_TIMEOUT_MULTIPLIER` 放大、单页 ~25min 墙钟），需用户拍板后才能作为验收口径。
- anchor 复跑 dom 腿 60,381 vs s10k151 判读 60,229＝+152：k128 域增益＋双页截断抖动带（±75），属基数漂移噪声，不入本窗修正（census 修正只动本窗实证差量）。

## 6. 残缺口主簇与下一步

放大轨口径下缺 1,002 的主杠杆：
- positional 族修复回摆 +132（刀127 窗回归修复，本流下一刀位）
- idlharness existence 簇 +14（同上）
- sanitizer-javascript-url ~783（预判在案，独立特性刀位）
- TT set-attributes ~1,000 簇余量

挂账：solodata solo rc=101 偶发 panic（输出全缓冲零日志；×8/×16/×28 三轮放大未复现，怀疑与静门链首腿负载残留相关，观察项）；刀127 机制级 bisect 待做；`ZwTimeoutMultiplier` 放大口径拍板。

## 附：日志清单

- 本轮六腿：`/tmp/k129-leg-{solodata,solorepl,domxpath,domparsing,dom,san,tt}.log`
- anchor 三腿：`/tmp/k129-anchor-{domleg,domparsing,tt}.log`
- 分刀 solo：`/tmp/k1652-{idlharness-any,idlharness-window,positional}.log`
- 放大：`/tmp/k129-{amp-datachg,amp-replace,x16-datachg,x28-datachg}.log`
- F 键集合对账中间件：`/tmp/f-{anchor,cur,k1652,k2,c1,a,b,c,d,e,w1,w2}.txt`（comm 输入）
