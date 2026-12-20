# DC-3 收官 · 九腿全量 census 直测 95,330P 越线＋守卫构建/测试/clippy 归档（2026-12-10）

- 日期：2026-12-10
- census 树基：`a59f16358`（刀k210b 收账后提交面；战役 14:05:48 发射时 HEAD，随后兄弟席并入刀k338/kb483 docs 均不改本 census 判读域）
- census bin：`88c52373`（`cargo build --release --bin zero-wpt-runner` test-guard 门内重建，缓存命中 1s；每腿前 md5 防置换守卫＋战役尾复核＝**bin 全程零置换、战役零 ABORT**）
- 语料基：pin `92cf24df3e`（刀k335 `6bcae6d8c` 12-09 全语料 bump 3159769338→92cf24df3e，三段 sync 75 目录、新拉 1,939/重拉 664——**非 css 子树，全部计分目录同窗升版**）
- 战役：`/tmp/dc3-maketest-chain.sh` 同型 launcher（Write 落盘＋setsid detach），14:05:48–14:32:42 全程 **26.9 min**，九腿串行（`--per-proc-mem 4 --total-mem 8 --time-limit 8400`）

## 1. 九腿实测表（bin 88c52373 · pin 92cf24df3e）

| 腿 | P | F | T | rc | 对锚判定 |
|---|---|---|---|---|---|
| testharness-dom | 60,906 | 2 | 4 | 1 | 对同日 k210b 电池面 60,945P/2F/5T：**F 恒等 2=2**（keypress-dispatch-crash＋idlharness @@unscopables 定谳红）、ΔP −39 落 Range-mutations 截断带（±150-370 在案）、T −1＝interface-objects 整页 wobble 本轮治愈态（k247 dom-base wobble 形 23P+1T↔23P/0T 双态在册）＝**同 bin 同语料跨语境一致** |
| testharness-web-components | 21,467 | 181 | 7 | 1 | **与 k210b 电池面 21,467P/181F/7T 逐字节同值**（Pass/Fail/Timeout 全等） |
| testharness-quirks | 6,389 | 594 | 0 | 1 | **与 k210b 全量 quirks 面 6,389P/594F 同值**（探针页删除后口径）＝k210b 判读数直测复现 |
| testharness-shadow-dom | 13 | 88 | 0 | 1 | 与 s10k161（12-04）恒等（13/88/0；shadow 语义面在 wc 腿防双计，独立套件＝10 页 testharness 子面，`testharness.rs:3662` 注释在案） |
| testharness-domparsing | 1,286 | 250 | 1 | 1 | 12-04 面 1,441P/104F/1T → −155P/+146F：**漂移归语料 pin 侧**（见 §3.2），F 家族聚集形非散点 |
| testharness-domxpath | 1,150 | 0 | 0 | 0 | 12-04 恒等（rc=0 唯一全绿腿） |
| testharness-sanitizer-api | 771 | 3 | 1 | 1 | 12-04 面 773P/5F/0T → −2P/−2F/+1T（T=stream-sanitizer-img-ctor；k65 期 san 残面 6F 同池） |
| testharness-trusted-types | 2,897 | 3 | 15 | 1 | P 与 12-04 恒等 2,897=2,897；F 1→3（zz 探针族已出语料后新面）、T 16→15 落位差 |
| testharness-webidl | 451 | 3 | 0 | 1 | 12-04 面 349P/93F → +102P/−90F（s10k156 首跑 +135、刀157 +422、刀158 +101、刀159 +214 链上增量在册，webidl F 池收口） |
| **合计** | **95,330** | **1,124** | **28** | | |

- **DC-3 校准线核对：95,330 ≥ 94,093 越线成立（直测余量 +1,237；对 Chrome 旧 pin 上限 99,690＝95.63%，高于 94.39% 线基 1.24 个百分点）。**
- 口径注记（沿 s10k161 §6）：本轮九腿＝我方腿集通过数直测，非 pin 全集对账；累计运行账本口径 96,850（k246 基 92,694＋gethtml 置换 +3,292＋k210b +864）与直测 95,330 差 −1,520，分解＝电池语境 vs solo 页预算语境的截断差（TT 15T/dom 4T/wc 7T）＋跨 pin 语料构成差；**同 bin 同语料同日双语境一致性（wc/quirks 逐字节恒等、dom 落带）证明差值非回退**。

## 2. 跨周对比与漂移分解（12-04 s10k161 实测 91,376 → 12-10 实测 95,330，Δ +3,954）

**前提：跨周对比全部语料混淆**——12-04 census 在 pin 31597693，本轮在 92cf24df3e（k335 12-09 全语料 bump）。逐腿 Δ 不作引擎级回退/增益定谳，只标已知构成：

- **wc +3,696P/−362F/−3T**：k247 gethtml 治愈 +3,292（账内）＋k246/k247 CE 簇收口＋语料构成差；本轮面与 k210b 电池逐字节恒等。
- **dom +794P/−20F**：F 池 22→2 定谳收口（f634df5f2 清红等他流已落修复＋本流 k210b 面）＋Range 带落位。
- **webidl +102P/−90F**：s10k156/刀157-159 链上增量在册＋新 pin 语料构成。
- **quirks −481P/+487F**：k210（12-06）重放通道回归 −1,345 → k210b（12-10）收复 +864；余 411F+31F 全驻 CSS 值解析面（k210b evidence 残面节逐族在册）＝值面刀蓝图挂账。残面归属＝新 pin 语料的值解析判据＋既有容差缺口，跨流协作项（03/rendering-compat）。
- **domparsing −155P/+146F**：11-27 校准审计在册——`domparsing/tentative/positional-methods.html`（348/348）、`stream-html-sanitizer.html`（204/204）、`positional-methods-with-parser-options.html`（160/160）等 46 文件/1,446 项旧时代为 **zw-only 未计分面**；新 pin 后入册计分且上游 12-04 快照版本断言更严（本轮 positional-methods 96F／with-parser-options 30F）。本轮 250F 分页分布：positional-methods 簇 138F／innerhtml-mxss 30F／stream-html 簇 48F＝**家族聚集面非散点回潮**；1T 页变更为 stream-sanitizer-img-ctor（12-04 为 stream-html-custom-element-sanitizer，后者本轮 18F 在册）。12-04 旧腿工件已清（/tmp 无 dc3-leg-*.log），页级 F 集对账不可复现，**漂移定性为语料 pin 侧构成变化（挂账：下轮 domparsing 对账腿重锚）**。
- **shadow-dom/domxpath 逐位恒等**；san/tt Δ≤2P 落位带。

## 3. 守卫构建/测试/clippy

- **clippy**：`./target/test-guard --per-proc-mem 6 --total-mem 12 --time-limit 1800 -- cargo clippy -p zero-dom -p zero-engine --all-targets -- -D warnings` rc=0（ea72deb95 树，14:35，`/tmp/dc3-clippy.log`→evidence/）。
- **fmt**：归档时树净（无待提交 .rs）；k210b 面 fmt rc=0 在册；make test 内置 fmt 前置门见下。
- **make test**：首跑（14:38）外层再包 12 GB 帽属双包裹错杀合法编译段（rc=124，OOM 防护文档 L1 设计＝编译段不受内存阈限、Makefile 内部 test-guard 4/8GB/900s 只包运行段）——改按守卫入口 `make guarded-test`（systemd cgroup MemoryMax=24G＋外层 timeout 8400 墙钟）重发，14:42:28–14:49:18 完跑＝**11,065P/37F rc=2**。**附带事件：target-disk-guard 触发 target/ 190 GB → 分级清理后全量清空**（census bin 随之消失；判读已闭、九腿日志先行归档 evidence/，无证据损失），make test 转全量重建。
- **make test F 面**：pipeline 4F（`tests::pipeline_inline`×2＋`pipeline::`×2）对 k247 基线同数；js_dom_bridge **33F** 对 k247 基线 25F＝+8。**+8F 归因 A/B 闭环**（双 worktree 独立 target、test-guard 门内、`cargo test -p zero-engine --lib js_dom_bridge`）：k210b 父面（`27b080a57^`＝pre-k210b，含 k271/k337/k335 窗）**P=2052/F=33**、k210b 面（`27b080a57`）**P=2056/F=33**、HEAD 面 33F——**三面 F 集逐名恒等（comm 双向零差），k210b 净贡献 +4P（恰 4 新 quirks_mode_gcs 钉测）零新 F；k338 亦零贡献（HEAD 同值）**。+8F 全归 12-07→12-10 intervening 窗（k271 promise-rejection shim 事件机、k337 offset-path compose 为候选，均他流刀号；k335 语料 bump 不涉单元测试），**归属他流不扩，挂账 bisect 或 js_dom_bridge 根修轮**。P 4,625→11,065 主因＝k335 语料 bump 后 runner 语料驱动测试扩容（+1,939 新拉），非口径变化。归因工件：`/tmp/dc3-arb-k210bp.log`、`/tmp/dc3-arb-k210b.log`（face 日志）、`/tmp/dc3-arb-chain.sh`；worktree 用后已清。**注**：worktree 冷构建须复制主 clone `.cargo/rusty_v8/archive`（symlink→`~/.cache/zero-web/rusty_v8/`）入 worktree 本地 `.cargo/rusty_v8/`，否则 v8 build.rs `copy_archive` NotFound rc=101——worktree 基线 A/B 的新前置坑，已两脸实操验证。

## 4. DC-3 判定与收官口径

- **验收线核对（11-27 冻结口径）**：95,330 ≥ 94,093 ✓。11-27 线按 pin 31597693 的 Chrome 上限 99,690×94.39% 冻结；语料已随 k335 升至 92cf24df3e——新 pin 语料只增不减（上游 12-04 快照新增测试入册），对冻结线构成保守方向（a fortiori）。
- **邻域无可归因回退**：刀k210b 电池 REG=0 双证（wc 三重集逐行恒等＋dom wobble 族全落）＋本轮同日跨语境一致（§1 对锚列）＝邻域干净。跨周漂移面 §2 全部语料混淆定性，无引擎级可归因回退在案。
- **收官复核挂账**（goal 条款「收官统一升级 WPT_REV 后按新全量口径复核」——升级已由 k335 落地，复核待执行）：① `tests/wpt-runner/scripts/wptfyi_gap.py` 新 pin 全口径重算（Chrome bound @ 92cf24df3e → 新 94.39% 线）；② 11-27 审计的 zw-only 46 文件/1,359 项回账核销（新 pin 已入册，positional-methods 族新版断言面 138F 需重判）；③ 漂移面 5,854 项新 pin 再审计。
- **保存**：九腿原始日志＋战役链日志＋clippy 日志已落 `docs/goal/wptfyi-dom/evidence/dc3-*.log`（.gitignore 忽略，本地存档）；本文件为分析归档（add -f 提交）；分片=九腿逐腿日志即有效分片。

## 附：工件

- 战役链日志 `/tmp/dc3-census.log`（14:05:48 LAUNCH → 14:32:42 DC3-CENSUS-DONE）；九腿日志 `/tmp/dc3-testharness-{dom,web-components,quirks,shadow-dom,domparsing,domxpath,sanitizer-api,trusted-types,webidl}.log`；重建日志 `/tmp/dc3-rebuild.log`。
- 链条脚本 `/tmp/dc3-maketest-chain.sh`（每腿 bin md5 守卫）；make test 链 `/tmp/dc3-maketest-chain.sh` v2（guarded-test＋外层墙钟）。
- 日志判读提取一律 `LC_ALL=C awk '/^Pass|^Fail|^Timeout/'`（grep 二进制失效坑在册）；页名取段 `split($0,b," :: "); split(b[1],c," "); 页=c[2]`。

## 追记（2026-12-10 晚，vintage 勘误）

本文件「语料基：pin 92cf24df3e…全部计分目录同窗升版」表述有误：刀k335 为 css 子树 sync，四 DOM 计分 fetch 脚本当时仍钉旧 pin 31597693，**本 census 实跑旧 pin 内容语料**（domparsing/tentative/* 路径为直接证据）。越线判定不受影响（冻结线 94,093 同为旧 pin 口径，分子/分母 vintage 同窗）。勘误与修正动作（fetch 脚本 bump＋镜像同步＋新语料重跑 96,431P）见 [dc3-recalib](2026-12-10-dc3-recalib-newpin-reaudit.md) §1。
