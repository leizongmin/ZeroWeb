# s10k152 刀127：Range-mutations-dataChange/replaceData 双页整页 Timeout 解除（pending 变异簿记 O(E) 四鲸修复）

日期：2026-12-03（本 clone /home/lei/work/ZeroWeb-3，evidence 目录 .md 留本地不入库）

## 定谳链（探针 series：probe1-17 / phase1-14 / scale1-2 / setupanat1-3 / opcost1-3 / rm-dc 系列 / attr1-4 / tag，页跑完全部剥离）

- **池定位**：dom/ranges 双长页＝Range-mutations-dataChange.html（Chrome/Firefox/Ladybird
  三家全票 2,808P）＋Range-mutations-replaceData.html（三家全票 1,146P）；我方双页整页
  Timeout 计 0。`<meta name=timeout content=long>` → 案预算 60s（runner CASE_TIMEOUT_LONG，
  R51 同款）。页面形态：每子测 setup 重建 testDiv（~9-30 节点）＋数千次 characterData/
  nodeValue/appendChild/removeChild 变异＋每 setup 2 个 live Range → 页生命周期内
  **pending 变异簿记与 Range 注册表条目数 E 随测试数线性增长**（每 setup 两 Range × 2,808
  测 ＋ 旧 testDiv 子树条目滞留）。
- **鲸① adjR/adjI 随注册表线性涨**（phase13：E=224 窗 adjR+adjI ≈1.6s；rm-dc 系列）：
  `__zwAdjustRangesForRemove/Insert` 逐条目 proxy `__zwHandle` get-trap 键读＋根游走
  µs-10µs/条目 × E。修＝三面：条目 WeakRef 登记解引用（死条目 deref undefined 即跳）＋
  **消零印记 `_zwHCDeadSet`**（WeakSet：pending-added 条目随 removeChild 剔除并盖印，
  adjust 循环头 O(1) 快筛跳死条目；重挂 revival 解印恢复索引登记）＋ 8192 容量压实
  （入表首槽已死即一次性保序滤死 WeakRef）。
- **鲸② 消零对冲条目 O(E) 扫描**（scale1/2）：`_zwPendingAdded` 数组消费面每查询全量扫
  已消零条目（detachedDiv 系每 setup +15 永不移除，R346 已注）。修＝印记 O(1) 跳过 +
  `PASet` 重建/R333/R119/R145/R3902b/gEBI 兜底各消费面墓碑跳过。
- **鲸③ gEBI 逐查询全树走查**（opcost 系列：gEBI 7→82ms/20 调；tag log）：
  `getElementById` 落 `[id="…"]` 复合查询不经 primitive 门 → `find_by_selector` 逐查询
  全树走查。修＝**gEBI 快道**（part05）：`[id="…"]` 选择器化主查（id Map O(1)，重复 id
  按树序取首＝DOM 标准 gEBI 语义）＋引号转义＋非法选择器字符枚举兜底。
- **鲸④ 查询唯一性索引逐查询重建**（bridge 键域考古）：`DOC_UNIQ_INDEX`/`FIND_SEL_MEMO`
  旧键含 `mut_count`（pending 队列长度——每变异翻新）与 `node_count`（slab 总数指纹），
  重变异页每查询 token 翻新 → 唯一性索引 O(n) 全量重建。90s 窗实测 q 4.1ms/调 +
  gEBI 4.8ms/调 ≈ 42s 即此两乘数。修＝**键域重定义**（zero-dom＋engine 双站）：
  - zero-dom `Document.content_rev`：选择器可观测内容代际（结构写点经
    `invalidate_query_pos_index` 失效契约统一 bump；属性写点 set/remove_attribute 元素
    分支就地 bump——id/class 进选择器匹配面；**文本值变化不 bump**——CharacterData
    内容与任何 selector 结果无关）＋ `instance_id` 进程级单调实例号（构造点铸造，
    重解析/换代必然换号，杜绝 Arc 地址复用与重解析 ABA）。
  - engine `UniqSelCtx`：`(html_ptr, doc_instance, drain_gen, view_gen, doc_rev,
    stale_served)` 替代旧 `(html_ptr, mut_count, drain_gen, view_gen, node_count)`；
    stale 服务走隔离键域（t-p126 DEF-1 契约保持）。文本变异/detached 创建不再翻新
    token；结构写点精确 bump（宁过勿漏）。
- **伴生面**：`_zwTagFast` memo 化 tag 读（part03 定义，part01/03/04/05/06 计 324 处
  `_realTag` 热点替换；100k 容量换代清零）＋ part05 `_zwSelNsCache`/tag 章 pending
  键从数组 length 换活性代际 `_zwPAGen`（「只删不增」窗 length 冻结 → 旧章 stale 命中）
  ＋ `_zwPRSelsMemo`/`_zwPRHdlsMemo` 查询漏斗 memo（apply 代际作废）＋ R155 全扫 memo
  miss 已证同代免全扫＋ `_zwPendingParsedForSel` 全量收集保持（R4000 既有语义）。

## 刀面（11 文件 +928/−469，探针全剥离后）

- crates/dom/src/document/mod.rs＋snapshot.rs：`content_rev`（Cell，&self 写点同
  `invalidate_query_pos_index` 式）＋ `instance_id`（`DOC_INSTANCE_SEQ` 进程级单调铸造，
  Document::new 与 builder 重建双构造点）。
- crates/engine/src/js_dom_bridge.rs：`UniqSelCtx` 键域重定义＋ `FIND_SEL_MEMO` 键同步＋
  `doc_uniq_index` token 同步＋ `primitive_find_by_selector`（`#x`/`tag.class`/`tag`
  严格字符域 O(1) 直查门）。
- crates/engine/src/js_dom_bridge/callbacks.rs：`uniq_sel_ctx` 换新键域两处构造点。
- crates/engine/src/js_dom_shim/part03.js：`_zwTagFast` 定义＋ adjR/adjD 消零印记快筛＋
  WeakRef 解引用＋ R155 memo。
- part04.js：removeChild 臂消零对冲＋ `_zwNotifyIteratorsRemove` 链（既有）＋ tag fast
  替换。
- part05.js：`_zwHCDeadSet`/`_zwPendByTag`/`_zwHCDeadHas`/登记解登函数＋ gEBI 快道＋
  `_zwPASet` 墓碑跳过＋ `_zwHCLiveInvalidate` 压实与展平根印＋ 漏斗 memo。
- part01/part06.js：tag fast 替换＋ `_makeRange` WeakRef 登记压实。
- crates/engine/src/js_dom_bridge_tests.rs＋part94.rs：既有 S1c 钉面换新键域构造点。
- crates/engine/src/js_dom_bridge_tests/part215_k127_hedge_gebi_tagidx_pins.rs（新）：
  四鲸可观察契约常驻钉面。

## 验证链

- 迭代轨（fix1-fix10，/tmp/k127-fix*.log）：F=0 全程恒等；整页 T 恒在直至终版；
  P 随探针负担与负载窗浮动（622→704→660→345）——**fix7-fix10 窗与兄弟流 ZeroWeb-2
  k252 电池＋构建窗重叠（load avg 219-236/16 核），墙钟剖面全部毒化不可比**
  （墙钟争抢伪影既有在案），终判以空闲窗终版跑为准。
- 终版（探针全剥离，拼接 md5 `3e46455b73ead06996006d23edfc3f99`）。
- **落库与 rebase（2026-12-03）**：刀体先 commit `423b40208`（guard 扫描 PASS 零发现）→
  `git pull --rebase` 并入远端 29 提交（k124-k128 宿主形/exclude 系＋css k251＋docs），
  零冲突重放＝`8824d897b`；交叠文件仅 bridge.rs/part05.js 且异域 hunks。
  **推送（02:1x+08）**：二次 rebase 并入 docs-only `d5bb9076f`（autostash 隔离写者
  part215 WIP，域不相交）→ 刀体终态 `273f2b7c6`，patch-id 复验仍 `c5d98c3558d59cbf…`
  ＝两轮 rebase 字节零漂移；part94 键域迁移修复随行 `666440eba`（纯测试面 44+/39−，
  核验席独立提交）；push `d5bb9076f..666440eba` 完成。终态 bin `56fb9332` 对已推树
  仍有效（part94 提交不含 release 面）。
- **组合态构建（组装时 HEAD＝8824d897b；part94 提交纯测试面，shim/bin 字节不变）**：
  shim 重组装 34 parts SYNTAX-OK（md5
  `0106a8c41522ad8c0213f1fe21fac7fc`，_zwHCDeadSet×16/_zwTagFast×325/__k127×0）；
  release bin `56fb933273c54aff23e3c6174c3cbf6e`（systemd scope 10G 守卫，3m41s；
  特征串 _zwHCDeadSet×16/_zwPendByTag×9/_zwTagFast×325/探针零）→ `/tmp/k127-arm.bin`。
  （/tmp/k127-arm.bin 曾见兄弟执行体先行拷入同 md5 字节＝内容核验正确收货，
  按并发轮文件误归属在案模式记账。）
- **验证臂（全 setsid 脱离发射，2026-12-03 01:50+08）**：
  - 钉测 `/tmp/k127-pins-run.sh` → /tmp/k127-pins.log＋k127-pins-status.txt
    （k12 过滤＝part215 *_k127 三面＋k12 家族；s1c 过滤＝part94 新键域钉面）
  - anchor bin `/tmp/k127-anchor-build.sh` → worktree /home/lei/work/zw3-k127anchor
    @fbcd5e546（origin/main 无刀127）独立 target → /tmp/k127base-arm.bin
  - 空闲窗主链 `/tmp/k127-idle-chain.sh` → /tmp/k127-idle-status.txt：
    静门（load<30 连续 12min）→ solo dataChange/replaceData → 腿面 domxpath/dom/
    domparsing（vs /tmp/k126b2-leg-*.log 锚）→ san/tt/wc A/B（anchor vs knife bin，
    anchor 未就绪则 SKIPPED 后补）
  - clippy（zero-dom+zero-engine --all-targets，10G scope）/tmp/k127-clippy.log
- 判读纪律：墙钟剖面仅在静门通过窗内可采；F∪T multiset comm＋Timeout tally＋ΔP 闭合
  四步判读脚本；fuzzy 页双臂各≥3 抽才归因。
- 钉测结果（pins v2 真跑 /tmp/k127-pins.log 02:01）：**s1c 四钉全绿**（part94 键域
  迁移正确性确认，S1C-EXIT=0）；part215 三 k127 钉红＝**钉面撰写缺陷非刀面缺陷**
  （Rust `\` 续行拼单行后行内 `//` 注释吞掉其后全部语句，`globalThis.__a1c` 永不
  赋值→left:"undefined"，execute 因脚本语法合法而 Ok；三钉此前从未真跑过——首发
  折于 part94 E0308）。
- **part206 form_submit_plain_face_k120 ⑩ 段红＝刀面真回归（k127 引入，已定谳已修）**：
  ①-⑨ 全过；`body.innerHTML='<div id=box120r><form id=fr>…'` 后 `getElementById('fr')`
  null → addEventListener TypeError。归因三步：①host 侧排除——replace_inner_html 经
  remove_child/append_child 双写点 bump content_rev（callbacks 假说否定）；②runner
  探针页（/tmp/k127-probe-wpt，bin 56fb9332，判读值嵌测试名）——**A-deep=false／
  B-top=true／C-comp=true／D-hash=true／E-tag=true／G-append=true／H-detached=false**
  ＝顶层 id 可见、深层 id 不可见、querySelector 三臂全可见、detached 门正确；
  ③anchor 基线（fbcd5e546，cargo test + test-guard /tmp/k120-baseline-anchor.log
  02:13 EXIT=0）＝pre-k127 绿 → **k127 引入**。根因（刀主实证＋核验席静态双独立
  收敛，/tmp/k127-VERIFIER-INTEL-k120-gEBI.md）：刀127 把 gEBI 主查从嵌套
  querySelector（其 R3902b 全 pending 扫带 R5331 锚点放行＝深层解析 id 唯一可达臂）
  换 base-only `__zw_query_match`（视图 doc 不应用 SetInnerHtml）后，`pending` 子树
  扫臂（part06 :8279-8297）的 in-doc 门（旧 :8286 三元）对无身份解析产物恒 false
  → findPendingId 永不进入；替换臂盘点「后续臂已完整覆盖」对该面证伪（byId 索引
  仅顶层——part05:8967「深层 id 挂账后置」既有债）。
  **修（刀主，part06.js :8279 门扩展）**：无 sel/handle 条目接 `_zwPendingNodeInDoc`
  （R5331 同源：顶层槽锚＋深层 parentNode 链爬升＋32 防环，纯谓词；覆盖核验席
  最小建议的纯槽门形）。**part215 注释形修复（15 处 `//`→`/* */`，python 笔数断言
  15/15 残留 0）＝刀主 02:05；核验席 02:12:41 叠加诊断网（__probe0/__tail/__fatal
  三自检＋fmt 折行）建于其上，两席收敛零冲突**。配套钉测（核验席建议深层 id 面）：
  刀主拟 add pins 后 k127 过滤复跑。腿面 A/B：〔待补〕；bench-gate 定向（JS 桥域）
  挂静窗后补跑（负载毒化窗禁测）。
- **k127.1 收口（02:16-02:35，三方同树协作）**：①核验席前实例 02:19:30 落 part04
  同根因互补修（innerHTML setter 物化子树补登 pending-id 索引 `_k152Reg`＋R125 尾
  扫深层剔除对偶——登记 O(物化子树) 命中 O(1)）；②02:20:02 pins3 首真跑＝
  K120-EXIT=0＋钉 4 ok＋**gebi_fastpath_selection_k127 (a) 红**：归因＝原钉期望
  true 与 spec 矛盾（getElementById 只搜树中节点），HEAD 侧原期望即错且被 part94
  E0308 编译断掩盖从未真跑，实际值恒 false＝引擎行为一直正确；核验席 02:21:54
  订正 true→false，pins3d 02:23:00 四钉全绿 K127-EXIT=0；③s1c 四钉 EXIT=0
  （pins v3，含 part04 编辑后编译）；④probe2（v3b release 重建 4m23s，bin
  b4f9b3ed86a34f79）八判读值全中 A-deep=true/H-detached=false＝k120 面 runner 级
  双证（v3b cp 被 555 权限挡未换装 /tmp/k127-arm.bin——probe2 执行体为
  target/release 直引，证据有效；idle-chain ①②腿 make 重建自动用已提交树、③
  knife 臂直引 $PWD/target/release＝b4f9b3ed，陈旧 arm.bin 与链无关）；⑤clippy
  -D warnings EXIT=0（part94 16 错清零后现树过）＋fmt 零 diff；⑥guard PASS
  （子代理全流程，0 发现 0 提醒）→ commit c518f52bd → rebase 渲染流 docs
  7a0467c47 → **1652b59f1 推送（7a0467c47..1652b59f1）**。分工归属（消息正文
  已载）：part04 补登＋(a) 订正＋诊断网＝核验席前实例；part06 门修＋注释形修复＋
  钉 4＝刀主。事故附记：anchor worktree 共享 target dev 槽毒化（E0599×41＝02:12
  pins3 首射 svc2 anchor test 档；writer `cargo clean -p zero-dom` 清槽自愈）——
  注意 K12=101（02:19:44）非编译面：pins v3 log `13 passed; 1 failed`＋
  `panicked at part215:327` ＝(a) 订正前旧断言真跑真败，订正后 pins3d 绿。
- **双席协同（/tmp/k127-VERIFIER-NOTICE-s10k151.md，01:54Z）**：兄弟执行体＝核验席，
  认领 part94 键域迁移修复（8824d897b 落库时 test cfg 破损：part94 13 处旧形
  `UniqSelCtx::new` E0308×16，K12 编译失败证据 /tmp/k127-pins.log；clippy
  --all-targets 同撞 101）＋守卫钉跑＋独立提交；本席（刀主）让位该文件，转轨
  rebase/重建/判读。其 v2 pins 脚本修正 rc 双读缺陷。
- **终版刀面全貌订正（核验席四修清单并入）**：终面＝四鲸（本档定谳链）＋核验席
  memo 层四修：①DOC_UNIQ_INDEX/FIND_SEL_MEMO 键域（同鲸④）②`_zwP39HandleSeen`
  桥穿越 memo＋`_zwTagFast` plain dict＋P39 epoch 章③`_zwR155Memo` sweep 负结果
  memo（章=_zwParentLinkGen t8 同源契约）④`_zwDocAllElements` 结果 memo（章=
  stamp+applyGen+PAGen+removedLen，挂 `_zwP39EpochInvalidate`）。_zwTagFast 替换
  点数两席口径 367（其 fix 系笔记）vs 325（终 shim grep）＝ Evolution 中途计数与
  终态差，以终态 grep 为准。
- **fix11 数据点（核验席判读）**：dataChange 90s 窗 ~471 测、**页 Timeout 未解除**
  ＝memo 层单兵不足；终面（四鲸＋memo 全量，bin 56fb9332）是否解除整页 T 全凭
  静窗 solo 判定（idle-chain 首步即靶页）。残余优化候选（其证据 fix11 tStk/gT）：
  gOPD trap 体量 10M×~1.5µs≈15s 平台、sweep 10.3k 次（_zwParentLinkGen 每变异
  翻转→memo 每批失效）→ child→parent O(1) 反查索引或 trap 快道。

## census

刀126 基 90,848P ＋ dataChange 2,808 ＋ replaceData 1,146 ＝ **94,802P（两页三家全票
口径），距 DC-3 校准线 ≥94,093 越线 −709**（终数以终版跑批实收为准）。

## 挂账

- 剩余缺口主簇（池地图）：sanitizer-javascript-url.html 783 vs 我方 42、
  domparsing stream/positional 族（~1,986）、TT set-attributes 族（~1,000）、
  webidl 语料导入（786）、dom 变体面（~75）、xml 导入（55）。
- 沿承 s10k151 清单全部有效。
- sel 路径（无 handle 容器）innerHTML 嵌套 id 洞挂账（k121b 家族，本轮只修
  handle 路径＝k120 实证面）。

