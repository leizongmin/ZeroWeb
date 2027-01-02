# WPT 同版本对账与实施计划

2026-12-29 · 用户决定直接切到与 Chrome aligned stable 一致的 WPT 版本 `378208ebc46feee452369329e2c06599f1d27ac8`，全部 WPT fetch/import pin 已统一切换；旧快照不可变，历史外部 reftest 语料另表保留。M0–M1 真实锁、R0 六片真实绑定审计、M3 旧/新 pin 真实桥接已完成；R1 已用 Chrome 159.0.8154.112 完成 pinned 子集/多目录诊断，R2 合成正/反例已验收，全量 Chrome oracle 与 weekly CI 继续。基于 ZeroWeb main `ea6b4648cbd09b80f723f34d5dece480d9d9dbdb`。本文件是版本迁移、计分与分片完整性的共同方案；[历史对账](wptfyi-gap-analysis.md)、[90%](wptfyi-90-plan.md)、[95%](wptfyi-95-plan.md) 的预算和专项原验收线保留。

## 0. 执行摘要

先把对账做准，再分派引擎缺口。以 wpt.fyi 三家 aligned stable 的同一上游 WPT 完整 SHA 建立新基线；旧 pin 语料与旧快照作为历史回归证据只读保留。2026-12-29 用户已明确授权直接切换默认 fetch/import pin 到 Chrome aligned SHA，切换记录在 `switch-decision.json`；旧/新 pin 单轮桥接已完成，三轮波动与 CI 快照继续。迁移完成后，所有专项使用同一清单、资源、变体身份及 CI 证据格式。Chrome 是主要差分参照，Firefox/Safari 提供互操作性参考；不是把 Chrome 的结果复制到 ZeroWeb。

## 1. 证据与计分边界

| 观察点（北京时间） | 全量子测 P/N | 双排除（encoding 与 third_party/test262） | HTML+DOM+CSS（仅同名一级目录） |
|---|---:|---:|---:|
| [A 16:36](https://github.com/leizongmin/ZeroWeb/commit/f2d1576639473aa1175cf2c43e1b2bb5d4629fe4) | 2,125,701 / 2,290,097（92.821%） | 927,595 / 1,083,584（85.604%） | 84.062% |
| [B 19:48](https://github.com/leizongmin/ZeroWeb/commit/6ed0560efe2a09fc03116c48c0d487132a0f64cf) | 2,132,027 / 2,290,098（93.098%） | 928,127 / 1,083,584（85.653%） | 84.071% |
| [C 22:33](https://github.com/leizongmin/ZeroWeb/commit/6e9a250ba434fc33d54582de569dd36bc46d4464) | 2,132,520 / 2,290,069（93.120%） | 928,620 / 1,083,557（85.701%） | 84.162% |

A→B 净增 6,326，其中 test262 恢复历史覆盖 5,794 项（非已证实引擎修复）；referrer-policy/gen +494 与 [crossorigin 缓存回归修复](https://github.com/leizongmin/ZeroWeb/commit/894a34af6f7088b4671c14b42f512567c767edbb) 有独立证据，其余净 +38 为多项波动。A/B 未取得完整逐案产物，不断言每一项具体状态。C 的 [CI 原始产物](https://github.com/leizongmin/ZeroWeb/actions/runs/52284683507) 显示 test262 language 六片原始 25,892 条、唯一 23,645 条，重叠 2,247；例如 statements/for 匹配 for-of/for-await-of/for-in。B/C 分组覆盖和 83,198 与全局 83,099 差 99，可能为变体映射后重复入账，不能直接扣 99 个子测。C reftest 因超时无有效 JSON；参见 [reftest 专项](../goal/wptfyi-reftest-alignment.md)。

B 的三家 stable WPT revision 为 378208ebc4（完整 [378208ebc46feee452369329e2c06599f1d27ac8](https://github.com/web-platform-tests/wpt/commit/378208ebc46feee452369329e2c06599f1d27ac8)），ZeroWeb 报告列出七种语料 pin。该 SHA 是首次新基线候选，不表示已经迁移或永远固定；执行时须核验三家 run 元数据和原始产物可用性。Chrome/Firefox/Safari/Ladybird 现有总率各自分母不同，不能直接作为严格差距，更不能从各家总数减去 ZeroWeb 的 encoding/test262 数量。

C 的一级目录：HTML 140,687 / 162,117，DOM 62,543 / 67,860，CSS 159,121 / 200,565。它们不等于 HTML/DOM 专项各自的冻结 pin/多目录目标计分。历史数字不得回填为同版本成绩。

## 2. 版本与语料契约

- FR-1（P0）：从 [wpt.fyi runs API](https://github.com/web-platform-tests/wpt.fyi/blob/main/api/README.md) 选择三家同 SHA aligned stable run；保存完整 WPT SHA、三家 run ID、浏览器版本、OS、原始结果 URL 与摘要哈希。不能仅锁截断 SHA 或 latest。Ladybird 仅在相同 revision 有有效结果时另表比较。Chromium checkout 中 Blink 自带 WPT、Chromium 私有用例、预期文件及本地 Chrome oracle 版本单独标注，不作为此公开基线。
- FR-2（P0）：用该 SHA 的上游 `wpt manifest`（[官方 runner 指南](https://web-platform-tests.org/running-tests/custom-runner.html)）作为用例枚举来源。统一锁定 HTML/DOM/CSS、testharness/reftest、resources、IDL、字体、参考页、服务端 handler 和各变体所需依赖；派生语料记录导入规则、源路径、文件摘要和本地补丁。复用现有 fetch/import 与缓存，不复制一套新系统。缓存身份至少包含 revision、manifest、导入器版本、内容摘要；损坏/缺依赖须明确失败，不把空目录当缓存命中。
- FR-3（P0）：保留旧 pin 与旧快照不可变，新增同 SHA 分支/独立目录。以相同旧引擎分别跑旧/新 pin，再在新 pin 比旧/新引擎。按新增、删除、改名、子测枚举变化、资源变化、覆盖恢复、真实语义改变分列；不能证明等价的改名不自动迁移。切换须经各活动专项确认冻结批次结束，旧验收线不自动降低或改变；新验收线按桥接清单重新核算并记录决策。失败时恢复旧 pin 默认，新基线仅诊断。

## 3. 完整性与计分契约

- FR-4（P0）：将 `tests/wpt-runner/scripts/wptfyi_gap.py` 的版本台账、变体映射、merge/coverage 作为现有实现接入点。规范身份为 (WPT SHA, manifest test type, 精确 test URL 含 query/worker/window 等变体, subtest name 或独立 case 状态)。源 .js 与生成 URL 关系只用于追踪，不把多个变体映射到同一个 window 测试。只有有计划证明互斥的数字切片可以合并；普通 query 不合并。映射后再去重，组/全局唯一集合必须守恒；冲突状态标记待复跑而非择优。重试保留尝试历史及最终选择依据。
- FR-5（P0）：`tests/wpt-runner/ci-shards.yml` 与 `.github/workflows/weekly.yml` 使用独立预期 manifest 清单生成分片计划；每片唯一 ID、完整计数、开始/结束状态和不可变产物。优先按稳定 case ID 分片，目录前缀使用边界匹配。并集=计划集合、交集为空，计划外/缺失/重复/截断/空 JSON、源码和二进制错配都不得推广为完整基线。缺片仍产生诊断快照，明确缺片及原因，允许补跑同一计划，不能静默记成 0 后当作引擎回退。沿用 [绑定门禁](../engineering/wpt-binding-gate.md) 绑定 ZeroWeb commit/tree、runner 二进制及后端/feature、语料 SHA/摘要、预期清单、聚合器版本、CI run/job/attempt；checkout 固定同一 commit，不让各 job 动态拉 main。同日结果以 run/attempt 分辨，不互相掩盖。
- FR-6（P0）：保留历史三家并集、逐路径最大子测数及 ZW 实跑修正的总率；新基线另报固定 manifest 的文件覆盖/全过与子测结果。对照有逐子测名字的同 SHA 原始结果，定义三家均通过集合、Chrome 通过集合、ZW 失败/未跑/环境阻塞/枚举差异及真实共同通过；summary_v2 只有计数时只做文件级或计数级近似，明确不可计算严格子测交集。子测分母来源与未知数量可见；不能从单个浏览器 summary 推断全量子测名。文件全过要求预期枚举完整。
- FR-7（P1）：同一报告输出全量、去 encoding、去 test262、双排除、一级 HTML/DOM/CSS 加权总率及分项（均列 P/N）；专项多目录按其既有归属另表。分开记录 FAIL、TIMEOUT、CRASH、SKIP/NOTRUN、PRECONDITION、环境受限及未知（缺产物），不得变成 Pass。按相同 case 区分新增覆盖、旧失败转通过、超时恢复、已有通过回退及上游变化；渲染另报，不能与子测相加。公开总率保留，不以双排除替代。
- FR-8（P1）：修复的行为仍由现有专项负责；使用相同资源与预算的旧/新二进制配对至少三轮核验波动，公共依赖修补另跑旧引擎+新环境。确定的真实功能修复才计引擎净增，并补常驻 WPT/等价回归。跑批经内存、时间守卫；不得为升分改上游断言、扩大容差或伪造状态。

## 4. 分阶段实施交接 / roadmap

| 阶段 | 责任与交付 | 完成判据 |
|---|---|---|
| M0 版本审计 | 对账专项；先跑现有 revisions 与 self-test，清点所有 fetch/import/CI pin 和旧基线 | 固定 SHA、run IDs、manifest 来源可追溯；每个语料入口有归属，旧 pin 快照只读保留 |
| M1 语料试点 | 同一专项维护共享导入与锁定；先 HTML/DOM/CSS 代表簇后扩齐 | 冷/热缓存摘要一致；删 IDL/资源、错 pin、缺参考页均被拒绝；真实变体枚举与 manifest 对齐 |
| M2 结果完整性 | 同一专项维护 CI 分片/聚合与绑定门禁；复用已有 test262 和 reftest 分片 | 合成 fixture 覆盖重叠前缀、query、worker、重复/冲突、空/截断/错 SHA；全局/分组守恒；缺片诊断不可发布为完整 |
| M3 双基线桥接 | 对账专项与 HTML/DOM/CSS/rendering-compat 协同 | 旧/新版本差额表、旧验收保留，新 SHA Chrome/ZW 可比文件及可获得的子测结果；2026-12-29 已记录 switch-decision 并切默认 |
| M4 持续对账 | 专项 agent 按已归类的 case 领取引擎缺口；对账专项维护周跑 | 所有计划片有效（包括六片 reftest），发布双口径、严格 reftest 独立账本，旧版本回归与新版本趋势分离 |

共享写面（fetch/import、runner 公共入口、ci-shards.yml、weekly.yml、对账聚合）由对账专项先认领，其他流先做各自已冻结语料上的独立诊断/回归。已有公共实现先核查并复用；涉及 CSS 布局、DOM 共享读视图、网络动态资源、WebDriver 和 testdriver 等改动，分别与现有负责流按 [Rally 运行规则](../rally/run-rules.md) 协调。提交拆成版本锁/完整性/桥接/专项；提交前核对最新 main，遇到同写面停止重叠修改，不覆盖他人结果。

建议每周检查可用 aligned stable 新版本，不自动更新固定 pin。每次正式升级先完成桥接；固定窗口内漂移 liveness 报告与正式分数独立。若公共 raw result 不可获取，M0/M1/M2 可继续，M3 严格子测对照保持未验证；可用实际 Chrome 在同一 WPT checkout 下补跑，记录其版本和环境，不假称为 wpt.fyi 同一 run。

## 5. 验收与风险

FR-1 至 FR-8 分别由 M0–M4 清单、合成故障 fixture、干净缓存、真实 guarded 小样本/全量 CI、逐案差额和常驻测试验证。老版本分数、同名一级目录统计和多目录专项验收线分离。无需同时完成所有引擎修复才能结束对账基础设施 goal，但须留下可信可领用的缺口列表。严格子测对照来源可用性与新基线阈值为待验证项；不虚构结果，不自动放宽旧目标。

Spec Lint：设计范围、共同职责、阶段先后、计分身份与故障验收已给出；具体锁文件/schema 命名留给实现时复用；逐子测原始结果可获得性、新基线完整运行及性能为未验证。本文不更改代码、语料 pin、历史快照或已冻结目标。

## 6. 实施进度（2026-12-28）

### M0 版本审计（已完成离线部分）

- 新增 [`wptfyi_aligned.py`](../../tests/wpt-runner/scripts/wptfyi_aligned.py)：`lock` / `verify-lock` 从既有 `wptfyi_gap.py fetch` 缓存生成并校验三家 aligned stable 同版本锁。锁文件 [`lock.json`](../../tests/wpt-runner/wptfyi-aligned/lock.json) 固定完整 SHA `378208ebc46feee452369329e2c06599f1d27ac8`、三家 run id、浏览器版本、OS、results/raw URL 与 summary 摘要哈希；拒绝截断 SHA、跨家 SHA 不一致、缺 run id/URL 和摘要漂移。`fetch` 现在同时写缓存内 `aligned-lock.json`。
- 2026-12-29 用户拍板“直接切到跟 chrome 一致的 wpt 版本”：`WPT_REV` / `DP_POSTPIN_REV` / `PIN_DRIFT_REV` 共 87 个脚本 90 处 pin 全部统一为 Chrome aligned stable SHA `378208ebc46feee452369329e2c06599f1d27ac8`（此前 7 个 pin 组合见 git 历史），决策记录在 [`switch-decision.json`](../../tests/wpt-runner/wptfyi-aligned/switch-decision.json)；`wptfyi_aligned.py audit-pins` 强制所有 pin 等于版本锁，旧快照不可变，历史外部 `zeroweb-wpt-data` v1.10 reftest 语料保留另表，不冒充同版本。
- 对照产品 Ladybird 只在完整 SHA 与三家 aligned 相同时才进对照列：`fetch` 校验戳记并清空不匹配的 `compare-runs.json`，`load_compare` 再按 aligned 完整 SHA 过滤，避免不同 revision 混入同版本对照。
- 本轮环境无外网，未重新拉取 wpt.fyi 或运行新 SHA 浏览器复跑；锁来自仓库内既有 `wptfyi-cache` 并已用摘要哈希校验。

### M1 语料完整性（工具已落地，语料迁移待新 SHA 语料就绪）

- `corpus-lock` / `corpus-verify` 以完整 revision + 上游 manifest 为枚举来源，记录精确 test URL（保留 query）、test 类型、source 与参考关系，逐文件 SHA-256、导入规则、本地补丁与依赖闭包；冷/热重复摘要一致；缺 test/source/参考页/显式依赖（含 IDL）、错 pin、错 manifest、额外漂移文件、空目录均拒绝。
- `manifest-cases` 保留 `.any.html` / `.any.worker.html` 等独立变体，不折叠成同一 window 测试。
- `wptfyi_aligned.py self-test` 覆盖上述正反例，全部通过。

### M2 结果完整性（工具完成，周跑接线继续）

- 新增 [`wptfyi_integrity.py`](../../tests/wpt-runner/scripts/wptfyi_integrity.py)：规范身份 `(WPT SHA, test type, 精确 URL, subtest)`；`map_runner_case` 歧义变体不折叠，普通 query 保留不合并，只有互斥数字切片才合并（重叠切片拒绝并诊断）；多次尝试保留历史，同身份冲突不择优、标待复跑；`plan_shards` 以 FNV-1a 64 stable case id 分片并校验 union=plan、交集为空；目录前缀用路径边界匹配；`aggregate` 校验每片唯一 ID、完整状态与起止时间、不可变产物摘要、绑定字段（源码 commit/tree、runner sha、后端/feature、语料 SHA/摘要、manifest、聚合器版本、CI run/job/attempt）、计划外/缺失/重复/截断/空 JSON、缺片与子测冲突；不完整产物输出诊断快照 `publishable=false` 并退出 2。`self-test` 覆盖全部合成故障 fixture。
- `wptfyi_gap.py coverage` 接入精确变体（多变体同在清单不择优选 window）、冲突文件不入账（单列 `conflict_files`）、数字切片互斥校验，并输出 `metrics_v2`：全量/去 encoding/去 test262/双排除/一级 HTML+DOM+CSS 加权 P/N、状态分解（FAIL/TIMEOUT/CRASH/SKIP/NOTRUN/PRECONDITION/UNSUPPORTED/UNKNOWN/OTHER）、环境受限子测与严格子测交集可用性声明（summary_v2 只有计数时明确不可计算）。另有 [`wptfyi_strict.py`](../../tests/wpt-runner/scripts/wptfyi_strict.py) 消费同 SHA 逐子测名原始结果，计算三家均通过/Chrome 通过/真实共同通过/ZW 失败/未跑/环境阻塞/枚举差异及逐 case 明细；`coverage --browser-raw` 或 `coverage --wptfyi-raw product=report.json` 可直接挂接（后者适配 wpt.fyi 原始 report.json 的 `results`/`tests`/列表形状），`self-test` 覆盖正反例与缺原始结果拒绝。
- `ci-shards.yml` test262 目录 filter 统一加尾 `/` 边界，`ci_discover_shards.py` 硬校验 test262 filter 分支边界与跨片不重叠，修复 C 中 for/for-of/for-in、new/new.target、in/instanceof 等子串吞并重叠（raw 25,892 vs 唯一 23,645 的根因）。
- `ci_discover_shards.py` 拒绝重复/空分片 name；周对新版 aligned lock 做漂移检查，仅记录与上传报告，不自动改固定 pin。

### M3 双基线桥接（默认 pin 已按用户决定切换；真实新 SHA 配对运行待 CI/联网）

- 新增 [`wptfyi_bridge.py`](../../tests/wpt-runner/scripts/wptfyi_bridge.py)：比较旧/新语料锁的 manifest 用例新增、删除、已验证改名（同 type/source 且文件摘要一致）、未验证改名（仅列候选，不自动迁移）、元数据变更、资源变化；按旧 pin/旧引擎、新 pin/旧引擎、新 pin/新引擎三阶段分类 `coverage_restored`、`manifest_added`、`result_lost`、`enumeration_change`、`fail_to_pass`、`timeout_recovered`、`pass_regression`、`upstream_resource_change` 等；旧验收记录始终保留，未提供完整配对结果前桥接报告不会伪造差额。`self-test` 通过。
- 默认 pin 切换已获用户 2026-12-29 显式批准（approve + note），`switch-decision.json` 留存；真实新 SHA 配对结果仍待联网/CI，历史成绩不补填。

- 离线专项门禁：`bash tests/wpt-runner/scripts/verify-wpt-aligned-reconciliation.sh` 串联全部 self-test、版本锁/摘要、drift-check、分片唯一/边界检查与本地 reftest 计划守恒，本机实跑 PASS。
### 2026-12-29 代理恢复后的真实 R0/M1 证据

- **M1 真实语料锁**：pinned 378208 reftest 语料已拉取（341 MB、75,792 文件、28,648 case），`wptfyi_aligned.py corpus-lock/corpus-verify` 通过：corpus digest `2171139e92b179743ff0bdced86089363de88d07f152a74852902390a7b02980`，manifest SHA-256 `aeeba7dfb601ea4dce0b60616ec2e18a9edbe14d88ec2d16890df58ffb16ff71`，required dependencies 43,464。旧 pin 315976 同法生成 69,010 文件/26,324 case 锁，digest `8e1a8ae9b5bf5bf80e4047bfbd9c4166a52a0a228b646e81ab435201d0e31ce3`。摘要入库 `reftest-corpus-lock-summary.json` 与 `reftest-pin-bridge-summary.json`，完整锁在本地 `/tmp`。
- **R0 六片真实运行**：当前 HEAD `b92904d14`、语料 378208、独立计划 28,648 case；六片 `[4810, 4706, 4728, 4883, 4749, 4772]` 与 runner 加载数完全一致；`audit --require-binding` **complete=true / publishable=true / diagnostics=0**，六片 meta 绑定 source commit/tree、runner SHA、corpus revision/digest、plan manifest、CI 字段。账本：普通通过 **23,089**、严格可信 **14,086**、近纯色待审 **1,284**、非严格通过 **8,178**、失败 **5,559**。
- **历史 CI 对照**：run 52319979916（head `ea6b4648`、同语料 378208）六片并集 28,648，无重复；账本 22,986/14,101/1,329/8,020/5,662。与当前本地运行差异来自 `ea6b4648 → b92904d14` 的引擎变更，不是语料漂移；历史 run 无独立计划/meta，仍标记不可发布。
- **同语料跨环境差异初算（FR-7/FR-8）**：CI run 52319979916（head `ea6b4648`）与本地 run（head `b92904d14`）使用同一 pinned 378208 语料，且 `ea6b4648..b92904d14` 无 `tests/wpt-runner/src`/Cargo 变更；`wptfyi_bridge.py` 初算 243 项状态变化（`fail_to_pass` 173、`pass_regression` 70）应归为 **CI 与本地环境/渲染波动**，不是引擎源码改进。该结果仅单轮，不改验收线。
- **FR-8 三轮稳定性（子集）**：`wptfyi_paired.py` 对旧/新 pin 的 `css/css-shapes` 各跑三轮（旧 232 案、新 245 案，同当前 runner 二进制）：共享 232 案全部三轮状态一致、`arm_only` 13（新 pin 新增）、`flaky_old_arm=0`/`flaky_new_arm=0`/`missing_round=0`/置信状态变化 0，`noise_free=true`。这是子集/同二进制三轮稳定性，不是未来引擎改动的 old/new 二进制全量配对，仍不改验收线。
- **FR-8 全量三轮配对**：同一 release runner 二进制（无 Rust/Cargo 变更）对旧 pin 315976（26,324 案）与新 pin 378208（28,648 案）各跑三轮；摘要 `tests/wpt-runner/wptfyi-aligned/reftest-fr8-full-summary.json`。各轮普通通过：旧 21,594/21,561/21,602（严格可信 13,432/13,403/13,433），新 23,111/23,077/23,067（严格可信 14,086/14,053/14,065）；本地新 pin 第 3 轮 `shard 4/6` 挂起，拆成 `4/12`+`10/12` 补齐（并集 28,648 无重复）。配对报告 `noise_free=false`：`flaky_old_arm=73`、`flaky_new_arm=66`、`missing_round=0`、`confirmed_improvement=41`、`confirmed_regression=78`、`confirmed_status_change=0`、`arm_only=3,212`、`unchanged=25,622`；`arm_only` 与 pin 桥接一致（new_only 2,768=2,544 新增+224 未验证改名；old_only 444=220 删除+224 未验证改名）。全量存在非确定性 flaky 用例，confirmed 差异仍归因于 pin/资源/环境而非引擎（同二进制、无 Rust/Cargo 变更），不据此改验收线；后续需定位 flaky 根因。
- **M3 真实旧/新 pin 桥接**：旧 pin 315976（六片 `[4444,4327,4330,4489,4333,4401]`，绑定审计 complete/publishable=true，账本 21,540/13,392/1,221/7,355/4,784）与新 pin 378208（六片 `[4810,4706,4728,4883,4749,4772]`，账本 23,089/14,086/1,284/8,178/5,559）用同一当前 runner 二进制（`ea6b..HEAD` 无 Rust/Cargo 变更）完成 `wptfyi_bridge.py` 真实桥接：`pin_delta` 3,194 项 = 新增 manifest 2,544、删除 manifest 220、未证明改名 224（仅列候选不迁移）、资源变化 63、fail→pass 71、pass→regression 72；`engine_delta` 0；旧验收记录保留，默认 pin 按 `switch-decision.json` 为 new。单轮结果，未做 FR-8 三轮配对波动。
- **R1 Chrome 159 子集诊断**：本机下载并运行与版本锁 Chrome 版本一致的 **Google Chrome 159.0.8154.112**（Linux Debian 13；headless 800×600，默认等图/等字体 + 80ms；pinned 378208 语料；截图只在本地 `/tmp`，`capture-oracle-per-dir.mjs` 新增 `ORACLE_DATA_DIR/ORACLE_OUT_DIR` 支持分离目录）。`css/css-shapes` 过滤 245 案：236 案有 Chrome oracle、9 案缺截图（捕获进程偶发断连/超时），严格真通过 **8（3.4%）**、近似通过 **29（12.3%）**、不一致 **199**，oracle-pass 37（15.7%），近纯色退化可疑 pass **0**。这是同版本 Chrome 的 pinned 语料子集诊断，不是全量基线，也不假称为 wpt.fyi 同一 run。2026-12-29 扩展采集并诊断两目录（同一 Chrome 159 / pinned 378208）：`css/css-tables` 181 案全部有 oracle，oracle-pass 114（63.0%）、退化可疑 12、credible 102（56.4%）、严格 19（10.5%）、近似 95（52.5%）、不一致 67；`css/css-position` 260 案全部有 oracle，oracle-pass 172（66.2%）、退化可疑 7、credible 165（63.5%）、严格 40（15.4%）、近似 132（50.8%）、不一致 88。最差项含 tables tentative collapsed-border-spanning-cells 23.47%、position overlay 100%；`css/css-grid` 1861 案（1860 有 oracle、1 缺截图，采集 2700 ok/3 fail）：oracle-pass 760（40.9%）、退化可疑 10、credible 750（40.3%）、严格 172（9.2%）、近似 588（31.6%）、不一致 1100；`css/css-flexbox` 945 案（914 有 oracle、31 缺）：oracle-pass 715（78.2%）、退化 23、credible 692（75.7%）、严格 152（16.6%）、近似 563（61.6%）、不一致 199；`css/css-backgrounds` 585 案（584 有 oracle、1 缺）：oracle-pass 415（71.1%）、退化 41、credible 374（64.0%）、严格 233（39.9%）、近似 182（31.2%）、不一致 169；`css/css-transforms` 795 案全有 oracle：oracle-pass 637（80.1%）、退化 47、credible 590（74.2%）、严格 173（21.8%）、近似 464（58.4%）、不一致 158；`css/css-multicol` 472 案全有 oracle：oracle-pass 326（69.1%）、退化 7、credible 319（67.6%）、严格 76（16.1%）、近似 250（53.0%）、不一致 146；`css/css-images` 497 案：oracle-pass 301（60.6%）、退化 12、credible 289（58.1%）、严格 152（30.6%）、近似 149（30.0%）、不一致 196；`css/css-values` 228 案：oracle-pass 160（70.2%）、退化 23、credible 137（60.1%）、严格 50（21.9%）、近似 110（48.2%）、不一致 68；`css/css-ui` 945 案：oracle-pass 883（93.4%）、退化 183、credible 700（74.1%）、严格 142（15.0%）、近似 741（78.4%）、不一致 62；`css/css-text`（含 `css-text-decor`，补采 476 张后）1923 案全有 oracle：oracle-pass 1127（58.6%）、退化 26、credible 1101（57.3%）、严格 527（27.4%）、近似 600（31.2%）、不一致 796；`css/css-break` 1236 案全有 oracle：oracle-pass 484（39.2%）、退化 8、credible 476（38.5%）、严格 28（2.3%）、近似 456（36.9%）、不一致 752；`css/css-overflow` 773 案全有 oracle：oracle-pass 438（56.7%）、退化 27、credible 411（53.2%）、严格 90（11.6%）、近似 348（45.0%）、不一致 335；`css/css-sizing` 618 案：oracle-pass 468（75.7%）、退化 1、credible 467（75.6%）、严格 118（19.1%）、近似 350（56.6%）、不一致 150；`css/css-contain` 445 案：oracle-pass 346（77.8%）、退化 22、credible 324（72.8%）、严格 73（16.4%）、近似 273（61.3%）、不一致 99；`css/css-gaps` 583 案：oracle-pass 263（45.1%）、退化 1、credible 262（44.9%）、严格 91（15.6%）、近似 172（29.5%）、不一致 320；`css/css-writing-modes` 1170 案（1169 有 oracle、1 缺）：oracle-pass 726（62.1%）、退化 3、credible 723（61.8%）、严格 516（44.1%）、近似 210（18.0%）、不一致 443；`css/css-fonts` 389 案：oracle-pass 167（42.9%）、退化 15、credible 152（39.1%）、严格 108（27.8%）、近似 59（15.2%）、不一致 222；`css/css-counter-styles` 423 案：oracle-pass 310（73.3%）、退化 58、credible 252（59.6%）、严格 23（5.4%）、近似 287（67.8%）、不一致 113；`css/css-view-transitions` 335 案：oracle-pass 30（9.0%）、退化 6、credible 24（7.2%）、严格 16（4.8%）、近似 14（4.2%）、不一致 305；`css/css-masking` 421 案：oracle-pass 188（44.7%）、退化 5、credible 183（43.5%）、严格 48（11.4%）、近似 140（33.3%）、不一致 233；`css/filter-effects` 408 案：oracle-pass 275（67.4%）、退化 10、credible 265（65.0%）、严格 154（37.7%）、近似 121（29.7%）、不一致 133；`css/css-anchor-position` 248 案：oracle-pass 47（19.0%）、退化 9、credible 38（15.3%）、严格 14（5.6%）、近似 33（13.3%）、不一致 201；`svg` 1071 案（1006 有 oracle、65 缺）：oracle-pass 609（60.5%）、退化 27、credible 582（57.9%）、严格 157（15.6%）、近似 452（44.9%）、不一致 397；`mathml` 273 案：oracle-pass 135（49.5%）、退化 32、credible 103（37.7%）、严格 33（12.1%）、近似 102（37.4%）、不一致 138；`css/css-inline` 216 案：oracle-pass 97（44.9%）、退化 0、credible 97（44.9%）、严格 45（20.8%）、近似 52（24.1%）、不一致 119；`css/css-scroll-snap` 26 案：oracle-pass 3（11.5%）、退化 0、credible 3（11.5%）、严格 0（0%）、近似 3（11.5%）、不一致 23；`css/selectors` 227 案：oracle-pass 156（68.7%）、退化 32、credible 124（54.6%）、严格 29（12.8%）、近似 127（55.9%）、不一致 71；`css/css-page` 231 案：oracle-pass 191（82.7%）、退化 73、credible 118（51.1%）、严格 104（45.0%）、近似 87（37.7%）、不一致 40；`css/css-forms` 17 案：oracle-pass 13（76.5%）、退化 2、credible 11（64.7%）、严格 4（23.5%）、近似 9（52.9%）、不一致 4；`css/css-borders` 282 案（266 有 oracle、16 缺）：oracle-pass 170（63.9%）、退化 6、credible 164（61.7%）、严格 55（20.7%）、近似 115（43.2%）、不一致 96；`css/css-pseudo` 274 案：oracle-pass 166（60.6%）、退化 26、credible 140（51.1%）、严格 21（7.7%）、近似 145（52.9%）、不一致 108；`css/css-color` 364 案（321 有 oracle、43 缺）：oracle-pass 248（77.3%）、退化 1、credible 247（76.9%）、严格 25（7.8%）、近似 223（69.5%）、不一致 73；`css/css-conditional` 173 案：oracle-pass 159（91.9%）、退化 51、credible 108（62.4%）、严格 60（34.7%）、近似 99（57.2%）、不一致 14；`css/css-display` 226 案：oracle-pass 90（39.8%）、退化 6、credible 84（37.2%）、严格 7（3.1%）、近似 83（36.7%）、不一致 136；`css/css-lists` 205 案（204 有 oracle、1 缺）：oracle-pass 174（85.3%）、退化 44、credible 130（63.7%）、严格 37（18.1%）、近似 137（67.2%）、不一致 30；`css/css-align` 84 案：oracle-pass 37（44.0%）、退化 0、credible 37（44.0%）、严格 3（3.6%）、近似 34（40.5%）、不一致 47；`shadow-dom` 50 案（37 有 oracle、13 缺）：oracle-pass 28（75.7%）、退化 9、credible 19（51.4%）、严格 8（21.6%）、近似 20（54.1%）、不一致 9；`css/cssom` 23 案：oracle-pass 17（73.9%）、退化 6、credible 11（47.8%）、严格 5（21.7%）、近似 12（52.2%）、不一致 6；`css/css-ruby` 142 案：oracle-pass 62（43.7%）、退化 8、credible 54（38.0%）、严格 9（6.3%）、近似 53（37.3%）、不一致 80；`css/css-variables` 183 案：oracle-pass 180（98.4%）、退化 2、credible 178（97.3%）、严格 2（1.1%）、近似 178（97.3%）、不一致 3；`css/cssom-view` 11 案：oracle-pass 9（81.8%）、退化 1、credible 8（72.7%）、严格 3（27.3%）、近似 6（54.5%）、不一致 2；`css/css-viewport` 113 案：oracle-pass 54（47.8%）、退化 2、credible 52（46.0%）、严格 33（29.2%）、近似 21（18.6%）、不一致 59；`css/css-animations` 0 reftest case（仅抓图 286）；`css/css-shadow` 114 案：oracle-pass 51（44.7%）、退化 3、credible 48（42.1%）、严格 4（3.5%）、近似 47（41.2%）、不一致 63；`css/css-highlight-api` 117 案：oracle-pass 85（72.6%）、退化 7、credible 78（66.7%）、严格 5（4.3%）、近似 80（68.4%）、不一致 32；`css/motion` 107 案：oracle-pass 21（19.6%）、退化 1、credible 20（18.7%）、严格 1（0.9%）、近似 20（18.7%）、不一致 86；`css/css-transitions` 0 reftest case；`selection` 92 案（86 有 oracle、6 缺）：oracle-pass 30（34.9%）、退化 0、credible 30（34.9%）、严格 3（3.5%）、近似 27（31.4%）、不一致 56；`html-ruby-extensions` 84 案：oracle-pass 1（1.2%）、退化 0、credible 1（1.2%）、严格 0（0%）、近似 1（1.2%）、不一致 83；`css/css-layout-api` 135 案：oracle-pass 130（96.3%）、退化 55、credible 75（55.6%）、严格 117（86.7%）、近似 13（9.6%）、不一致 5；`css/css-cascade` 51 案：oracle-pass 39（76.5%）、退化 3、credible 36（70.6%）、严格 5（9.8%）、近似 34（66.7%）、不一致 12；`css/CSS2` 采集超时仅抓 1588 张，未纳入诊断；仍为目录子集诊断，不是全量基线。
- **R1 Chrome 159 小目录扩展**：新采 25 个目录（css-typed-om、css-paint-api、css-content、compositing、css-properties-values-api、mediaqueries、css-scrollbars、css-box、css-logical、css-scroll-anchoring、css-will-change、css-mixins、css-color-adjust、printing、css-nesting、css-syntax、css-font-loading、css-image-animation、css-rhythm、css-navigation、geometry、css-color-hdr、css-gcpm、css-style-attr、css-exclusions）：cases 619、有 oracle 618、oracle-pass 333、退化 56、credible 277、严格 134、近似 199、不一致 285。全部 Chrome 159 目录汇总（77 目录、21,072 案有 oracle：严格 3,924、近似 8,716、不一致 8,432）见 `tests/wpt-runner/wptfyi-aligned/chrome159-oracle-summary.json`；`css/CSS2` 仍未完成，不纳入汇总。
- **R2 既有 oracle 诊断（旧冻结语料，不改验收线）**：`zero-wpt-runner reftest-oracle css-grid` 在既有 `wpt-data` v1.10 + oracle-shots 上跑 49 案：真通过 12（24.5%）、近似通过 21（42.9%）、不一致 16；检出 3 个近纯色退化可疑 pass。该结果验证近纯色/严格三态/误绿可疑旗标仍生效，但属于旧冻结渲染基线，不是 pinned 378208 或 Chrome 159 全量对照。2026-12-29 补充合成 oracle 正/反例验收（`/tmp/opencode/r2-oracle` 本地证据，`REFTEST_INCLUDE_RENDER_DOMAINS=1`，release runner 经 `test-guard` 4GB/8GB/120s）：5 个合成 case 中 false-green（空白 test + 纯白 oracle）原始 oracle-pass 但被近纯色退化排除；true-green（黑块精确匹配）严格可信通过；small-noise（单像素 ±1 通道噪声）严格通过（不误红）；near-pass（625 像素差异 0.13%）判近似通过而非严格；mismatch（2.08%）判不一致（不误绿）。汇总 oracle-pass 4/5（80%）、退化可疑 1、credible 3/5（60%）、严格 3/5、近似 1/5、不一致 1/5；阈值/判据未改，合成 fixture 不作为 WPT 基线。

### M4 持续对账（进行中，test262 分片去重已修）

- 周跑已加入 aligned lock 生成与 drift-check artifact（不自动改锁）；双口径 `coverage` 快照支持附加 reftest 六片审计，审计不完整时只保留诊断快照/artifact、跳过回写 main；coverage/discover/reftest/aggregate 作业 checkout 固定为同一 `github.sha`，不在中途动态拉 main。
- 新增 [`wptfyi_reftest.py`](../../tests/wpt-runner/scripts/wptfyi_reftest.py)：按 runner 文件加载规则（skip list、render 面解锁、参考页排除、`<link rel=match|mismatch>`、query 剥离、about:blank、fuzzy/print 元数据）独立枚举 case，按 Rust 同款 FNV-1a 64 原始 case id 生成六片计划；`audit` 校验每片 JSON/计数/计划外/重复/缺片/跨片并集=计划、普通通过/严格可信通过/近纯色待审/非严格通过/失败/缺失账本，并校验每片 meta 的不可变产物摘要与绑定字段（源码 commit/tree、runner 哈希、后端/feature、语料 revision/摘要、计划 manifest、聚合器版本、CI run/job/attempt）。`self-test` 覆盖缺片/空/截断/计划外/计数不符/绑定缺失与近纯色分类。
- 本地旧语料 `tests/wpt-runner/wpt-data` 验证：独立计划六片计数 `[3468, 3380, 3446, 3597, 3469, 3506]` 与 runner `reftest-upstream --case-shard N/6` 启动打印的六片 case 数逐一相同；因本地无 pinned 378208 语料与联网，真实新基线六片复跑仍由 weekly CI 产出证据，不伪填历史成绩。
- 真实 pinned 六片产物（CI run [52319979916](https://github.com/leizongmin/ZeroWeb/actions/runs/52319979916)，head `ea6b4648`，语料 pin 378208）已用新增 `wptfyi_reftest.py audit-shard-set` 审计：六片 `[4810, 4706, 4728, 4883, 4749, 4772]`，并集=总数 **28,648**，无重复/错片/非法条目；普通通过 22,986、严格可信 14,101、近纯色待审 1,329、非严格通过 8,020、失败 5,662。该 run 早于计划/meta 代码，故 `publishable=false`、`plan_coverage_verified=false`，只作历史分片完整性证据，不替代当前带独立计划的六片基线。已取消被旧 run 阻塞的旧代码 run 52340847483 与 52319979916，并触发当前 main（`ec6e2172b`）weekly coverage run [52352395904](https://github.com/leizongmin/ZeroWeb/actions/runs/52352395904)。该 run 六个 reftest 分片已完成并下载审计：计划 28,648、六片并集 28,648、`complete/publishable=true`、`diagnostics=0`、绑定齐全（source commit `ec6e2172b`/tree、runner SHA、corpus 378208、plan manifest、CI run/job/attempt）；账本普通 22,964/严格 14,088/近纯色 1,324/非严格 8,012/失败 5,684。aggregate 因结果目录混入 `reftest-plan.json`/`reftest-audit.json`/`*.meta.json` 被 runner 结果加载器误读而失败，已新增 `runner_result_files` 统一过滤并加 self-test；该 run 的 4 个 testharness 分片失败作为语料/环境缺口保留，未静默计 0：service-workers tier-a 资产 manifest 与新 pin 不匹配（已生成 `tests/wpt-runner/service-worker-assets-378208/` 新 pin 清单，保留 archive 原清单；259 项 @378208 + 22 项上游已删路径显式保留源 revision，脚本自动映射并通过 tier-a/next-wave/message-lifecycle 本地验证）；misc 的 `fetch-canvas-subset.sh` 遇到 404/403 目录 `html/canvas/element/global-hdr-headroom` 直接退出，已改为记录并跳过缺目录；ui-edit 实测 3600s 截断，time_limit 提额 7200；test262-language-d 提额 script_timeout 600s / case_timeout 60s（失败原因日志缺失，保守提额，下一 run 复核）。已触发修复后的当前 main（`7edf00754`）weekly coverage run [52394493200](https://github.com/leizongmin/ZeroWeb/actions/runs/52394493200) 复核；该 run 六片 reftest 已完成并下载审计：计划 28,648、`complete/publishable=true`、`diagnostics=0`、绑定齐全（source commit `7edf00754`/tree、runner SHA、corpus 378208、plan manifest、CI run/job/attempt），账本普通 22,919/严格 14,045/近纯色 1,323/非严格 8,012/失败 5,729。与 run 52352395904（22,964/14,088）同源码无 Rust/Cargo 变更，差异归因 CI 环境/渲染波动。run 52394493200 最终 137 jobs：130 success、6 skipped、1 failure；全部 136 个 reftest/testharness 分片成功（修复后的 service-workers、misc、ui-edit、test262-language-d 均通过），唯一失败为 `wptfyi-coverage-aggregate`。失败原因：环比护栏拿新快照与 `coverage-2026-12-28.json`（旧混合 pin 语料）直接比 topdir 通过数，把 pin 切换误报为 9 个 suite 回归（如 WebCryptoAPI 70,141→35,093）；已修 `guard_against_previous` 在 `meta.corpus_revs` 集合变化时跳过比较并输出告警，补 pin 变更 self-test；本地对 12-29 快照复算护栏返回空，离线专项门禁 PASS。该 run 的 `wptfyi-coverage` artifact 已下载核验：`totals` den_files 129,898 / covered_files 86,219 / uncovered 43,679 / zw_full_pass 70,840 / den_subtests 2,289,151 / zw_passes 2,032,799（pass_rate 88.80%，coverage_file_rate 66.37%，conflict_files 577）；`metrics_v2` scopes：all 2,032,799/2,289,151（88.80%）、no_encoding 892,685/1,136,685（78.53%）、no_test262 2,003,637/2,235,108（89.64%）、double_excluded 863,523/1,082,642（79.76%）、html_dom_css 355,002/430,089（82.54%）；`strict_subtest_comparison.available=false`（wpt.fyi summary_v2 只有计数，缺逐子测原始结果）；`reftest_audit` complete/publishable=true、diagnostics=0，账本 22,919/14,045/1,323/8,012/5,729。该快照因 aggregate 护栏失败未回写 main。已用修复后的 main（`a66d7e8c9`）重跑 weekly coverage run [52418743276](https://github.com/leizongmin/ZeroWeb/actions/runs/52418743276)：全部 137 jobs 为 131 success / 6 skipped / 0 failure，aggregate 成功把 `coverage-2026-12-29.json/.md` 回写 main（提交 `9c72bfd13`）。发布快照：totals den_files 129,898 / covered_files 86,220 / uncovered 43,678 / zw_full_pass 70,875 / den_subtests 2,289,151 / zw_passes 2,032,856（pass_rate 88.80%，coverage_file_rate 66.38%，conflict_files 576）；metrics_v2：all 88.80%、no_encoding 892,742/1,136,685（78.54%）、no_test262 2,003,694/2,235,108（89.65%）、double_excluded 863,580/1,082,642（79.77%）、html_dom_css 355,053/430,088（82.55%）；`strict_subtest_comparison.available=false`；`reftest_audit` complete/publishable=true、diagnostics=0，账本 22,950/14,087/1,323/8,000/5,698。与 run 52394493200 artifact（2,032,799/2,289,151）相比 +57 子测，符合 CI 环境/渲染波动，不是引擎变更。该快照对应的 Pages 部署 run 52440536144 因 `deploy-pages` 未找到 artifact 失败，站点一度仍显示 12-28 的 93.12% 旧混合 pin 快照；手动 dispatch `pages.yml` run 52526437867 已成功部署 12-29 快照（88.80%）。
- 旧验收线与 `rendering-compat` oracle 指标不变；R1 已完成 Chrome 159 子集诊断，全量 Chrome oracle 与 R2 误绿/误红正反例继续按 `wptfyi-reftest-alignment.md` 执行。

## 7. 新基线缺口优先级（2026-12-29，用户确认方向；2026-12-30 首轮目标 96%+，最终目标 100%）

**最终目标（2026-12-30 用户确认）**：全量同版本通过率冲刺 **100%**；96% 为首轮阶段里程碑。默认优先级仍是“收益大的先修，难啃的放后面”：先回收覆盖/资产/变体/分片类可批量恢复的缺口，再按共享根因处理引擎失败，最后处理 WebDriver/复杂安全策略/大型渲染基础设施等高难项。

全量新基线 `coverage-2026-12-30`：通过率 92.76%（2,123,533 / 2,289,263），缺口 **165,730 子测**（1pp ≈ 22,893 子测）。按“全量百分比按子测等权，优先缺口大、接入/修复可行、验证成本低”排序；执行前必须用 `wptfyi_gap.py coverage` 把各 suite 的缺口拆成未覆盖（UNKNOWN）、FAIL、TIMEOUT、环境受限等，覆盖恢复与引擎修复分开记账，不得修改断言或放宽阈值。

首轮 96% 里程碑的第一梯队（按当前快照）：运行中的 net-api 变体修复（url 预计 +约 3,952）、html 内 `html/dom` 7,317 / `html/semantics` 7,129 / `html/canvas` 3,343 / `html/rendering` 2,817 / `html/browsers` 2,273（多数为未覆盖文件与失败簇）、`editing/other` 4,273、`dom/nodes` 2,601 / `dom` 1,769、css 内 `css/css-grid` 2,228 / `css/css-align` 2,217 / `css/cssom` 1,811 / `css/selectors` 1,614 / `css/cssom-view` 1,542 / `css/css-cascade` 1,542；`webdriver` 10,712 需先评估 harness 可复用性（0 覆盖，不盲投）；`content-security-policy/gen` 2,240、`fetch/metadata` 1,754、`input-events` 1,672、`service-workers` 1,649 等按共享根因和可行性排后。

| 一级目录 | 缺口子测 | 当前通过 / 分母 | 备注 |
|---|---:|---:|---|
| css | 41,104 | 159,454 / 200,558 | 覆盖已较全，主要是失败簇 |
| WebCryptoAPI | 35,805 | 35,093 / 70,898 | 覆盖恢复优先：derive_bits_keys 12,472、modern-algos 7,546、generateKey 5,781、import_export 5,322、secure-curves 1,854 |
| html | 28,610 | 133,048 / 161,658 | semantics 7,627、dom 7,317、canvas 3,343、rendering 2,813、browsers 2,377 |
| third_party/test262 | 24,881 | 29,162 / 54,043 | 覆盖恢复/枚举核查优先 |
| encoding | 12,352 | 1,140,114 / 1,152,466 | 覆盖率已高，剩余缺口可先核查 |
| webdriver | 10,712 | 0 / 10,712 | 0 覆盖；先评估 harness/能力可复用性，不盲投 |
| editing | 7,808 | 109,463 / 117,271 | editing/other 4,323、editing/run 1,900 |
| url | 7,664 | 5,519 / 13,183 | 覆盖恢复优先 |
| fetch | 6,748 | 6,631 / 13,379 | fetch/api 2,681、fetch/metadata 1,809 |
| dom | 5,321 | 62,551 / 67,872 | dom/nodes 2,603、dom 1,769 |

执行顺序：

1. **第一梯队（覆盖恢复/接入）**：WebCryptoAPI、test262、encoding、url、fetch、service-workers（2,735）中 harness 已支持且缺口大的套件；每批先做精确变体/分片绑定与旧快照对比，标注“覆盖恢复”，不计作引擎改进。`webdriver` 缺口虽大，但需先验证 harness 与浏览器能力。
2. **第二梯队（已有覆盖的失败/超时，按共享根因）**：`html/semantics`、`html/dom`、`html/canvas`、`html/rendering`、`css/css-grid`、`css/css-align`、`css/cssom`、`editing/other`、`dom/nodes`、`IndexedDB`、`webaudio` 等；优先一个根因能同时带动多个目录的簇，并补常驻回归。
3. **第三梯队（高难/低杠杆暂后）**：`content-security-policy`（CSP/gen 2,240，当前 921 / 4,899）、`webgl`（2,152）、`webcodecs`（2,945）、`websockets`（2,021）、`webrtc`（1,694）及需要完整基础设施的套件；没有明确共享修复路径前不优先投入。

历史 `93.12%` 是旧混合 pin 快照，不作为新基线目标；新基线目标是先把当前 256,295 缺口按上述梯队逐批收敛，并持续保持快照/分片/绑定门禁通过。

### 2026-12-29 更新：`.any.js` 显式 worker 腿的 window 变体映射修复（覆盖恢复，非引擎改进）

本地跑通 WebCryptoAPI `testharness-webcrypto --json`：272 case（137 window + 135 worker）、70,909 子测、通过 70,179 / 失败 730。核对发现 `coverage-2026-12-29` 只计入了 worker 变体（WebCryptoAPI 总通过 35,093），window 腿源名 `foo.any.js` 因 manifest 同时存在 `.any.html` 与 `.any.worker.html` 被判 `ambiguous_variant` 而整批落到 UNKNOWN，形成约 35k 的假缺口。修复 `wptfyi_gap.py`：对同时上报 `.any.worker.js` 的 `.any.js` 源名，按显式 worker 腿证据解析到 window `.any.html`（含分片组）；未上报 worker 腿时仍保持歧义、不猜测。自测覆盖普通与分片分支；本地以同缓存重算 WebCrypto 结果后 272 案全部解析，WebCryptoAPI 通过数从 35,093 恢复为 70,179（+35,086；属于覆盖恢复，不是引擎改进）。该修复需下一次 weekly coverage 才进入发布快照。

### 2026-12-29 更新：test262 `built-ins` 分片 filter 修复（覆盖恢复，非引擎改进）

run 52418743276 的 test262 分片结果核验发现：`test262-builtins-a/b` 两片虽成功但各产 0 案（JSON 为 `[]`）。原因是 `ci-shards.yml` filter 写成 `third_party/test262/test/built-ins/A/` 等“首字母目录”，而真实目录是 `Array/`、`Object/` 等完整名，路径边界永远不命中，导致 23,909 个 built-ins 文件从未运行，构成 test262 24,881 缺口的主体。已改为按 built-ins 下 64 个真实一级子目录逐一列出并等分两片（a 11,955 / b 11,954 文件，无重叠、无遗漏，已用缓存清单核对）；`ci_discover_shards.py` 校验通过。下一次 weekly coverage 将首次实际运行该语料。run 52539621356 的 builtins 分片产物已核验：a 11,951 案、b 11,954 案（合计 23,905 案 / 23,909 子测），Pass 23,018、Fail 846、Timeout 45；23,905 案全部解析到 manifest，剩余 4 个 manifest 文件受 runner skip 规则影响未入账。test262 built-ins 从“整块 0 案”恢复为 23,018 个通过子测（覆盖恢复，非引擎改进）。

### 2026-12-30 新快照：覆盖恢复已进入 main

run 52539621356（head `0f3a7a9d5`）全部 137 jobs：131 success / 6 skipped / 0 failure；aggregate 成功回写 `coverage-2026-12-29.json/.md`（提交 `3e563156b`）。该轮快照：全量 **92.75%**（2,123,353 / 2,289,262），文件覆盖 **85.82%**（111,478 / 129,898），全过文件 95,199，conflict 578；`metrics_v2`：no_encoding 85.45%、no_test262 92.66%、double_excluded 84.90%、html_dom_css 82.86%；六片 reftest 审计 complete/publishable=true、diagnostics=0，账本 23,048/14,180/1,317/8,009/5,600。与上一版 12-29 快照（约 88.8%、2,032,973/2,289,153）相比 +90,380 子测、+3.94pp，文件覆盖 +19.44pp，总缺口从 256,295 降至 **165,941**。

run 52597787536（head `11756c5fa`，html-semantics 支撑资产补齐）全部 137 jobs：131 success / 6 skipped / 0 failure；新快照全量 **92.76%**（2,123,471 / 2,289,260），文件覆盖 **85.83%**（111,487 / 129,898），全过文件 95,219，conflict 569；`metrics_v2`：no_encoding 85.46%、no_test262 92.67%、double_excluded 84.91%、html_dom_css 82.88%；六片 reftest 审计 complete/publishable=true、diagnostics=0，账本 23,053/14,178/1,324/8,014/5,595。`html/semantics` 15,875 → 16,026（+151），`token`/`get_host_info`/`pressAccessKey` 目标错误在 `html-sem-a/b` 产物中为 0 条；仍属覆盖恢复，不改断言。

覆盖恢复归因（均非引擎改进）：

- WebCryptoAPI：35,093 → **70,179**（+35,086），覆盖文件 169 → 336/340；来自 `.any.js` window 腿显式 worker 腿解析修复。
- test262：29,162 → **52,180**（+23,018），覆盖文件 30,090 → 53,995/54,042；来自 built-ins 分片 filter 修复（23,905 案全部入账，Pass 23,018/Fail 846/Timeout 45）。
- encoding 顶层：12,011 → **23,339**（+11,328），覆盖 48 → 82/96；同源 window 变体恢复。
- url：5,519 → **6,619**（+1,100），覆盖 27 → 48/79；同源恢复，仍有 31 个 query 变体文件未跑。
- fetch/xhr/streams/eventsource/html-syntax 等同源 window 腿恢复，合计构成剩余增量。

新缺口排序（总 165,789）：css 40,942（24.7%）、html 27,472（16.6%）、webdriver 10,712（0 覆盖）、editing 7,682、url 6,564、dom 5,322、fetch 4,010、content-security-policy 3,978、svg 3,946、service-workers 2,554、referrer-policy 2,281、webaudio 2,198；`third_party/test262` 已降至 1,868。下一批优先：html 内 `html/dom` 7,317、`html/semantics` 7,271、`html/canvas` 3,343、`html/rendering` 2,818、`html/browsers` 2,273；css 内 `css/css-grid` 2,229、`css/css-align` 2,217、`css/cssom` 1,811、`css/selectors` 1,614；url 的 31 个 query 变体文件与 webdriver 的 harness 可行性评估。与旧峰值 93.12% 相比仅差 **8,288 子测**。


### 2026-12-30 下一批：html-semantics 跨目录支撑资产补齐

对 run 52539621356 的 `html-sem-a/b` 产物按失败消息聚类，发现一批同源假 Fail：`ReferenceError: token is not defined`、`get_host_info is not defined`、`pressAccessKey is not defined`，对应缺失 `/common/utils.js`、`/common/get-host-info.sub.js`、`/resources/accesskey.js`。CI 新鲜语料只执行 html-sem 分片的 fetch 链，未包含其他 goal 顺带拉取的这三件资产；本地因其他 goal 已拉而不暴露。已在 `25-html-semantics-compat.sh` 显式补拉（幂等）。run 52597787536 已核验：目标错误在 `html-sem-a/b` 产物中为 0 条，`html/semantics` 15,875→16,026（+151）；仍按覆盖恢复记账，不改断言。

### 2026-12-30 下一批：dom 支撑资产补齐

对 run 52539621356 的 `syntax-dom` 产物按失败消息聚类，发现 `addFrame`/`addSrcFrame`/`garbageCollect` 缺失，对应 `dom/events/resources/not-fully-active-helpers.js` 与 `/common/gc.js` 未被 `fetch-dom-subset.sh` 拉取（`fetch_dir_html` 不递归 resources/ 子目录）。已在该脚本显式补拉两件资产（幂等），预计消除 `dom/events/event-listener-not-fully-active-*` 与 `dom/nodes/attr-identity-preserved-across-gc.html` 等假 Fail；需下一轮 weekly coverage 核验实际恢复量，不改断言。

### 2026-12-30 下一批：net-api query 变体展开

`url/a-element.html`、`url/url-constructor.any.js` 等以 `<meta name="variant">` / `// META: variant=` 声明 `?include=`/`?exclude=` 变体，但 `run_net_api_cases` 未开启 `expand_variants`/`any_js_variants`，导致 wpt.fyi 清单中 31 个 url 变体文件（约 6.5k 子测）未跑。已在 net-api 通道开启两项变体枚举（net-api 语料内仅 url/fetch/xhr 少量文件声明变体，不改变基础 URL 记账）。本地验证：`testharness-net-api --json url/` 74 案（28 个 query 变体）/10,821 子测，Pass 10,571、Fail 250；url 清单 79 文件中 74 个解析入账、仅剩 5 个未跑，较旧快照 url 6,619/13,183 预计 +约 3,952 子测。`fetch/` 本地 454 案/6,736 子测（7 个 query 变体），Pass 6,503、Fail 225、Timeout 5、NotRun 3。需下一轮 weekly coverage 核验实际恢复量，不改断言。

### 2026-12-30 下一批：html-rendering / canvas-manual / html-infra 支撑资产补齐

按 `catch-all-4` 与 `misc` 产物失败消息定位三组跨目录资产缺口（CI 分片新鲜语料隔离导致本地不暴露）：

- `html/rendering/bidi-rendering/unicode-bidi-ua-rules.html` 引用 `html/resources/common.js`（`HTML5_ELEMENTS`），`56-wptfyi-html-rendering.sh` 补拉。
- `html/canvas/element/manual/draw-element-image/canvas-content-attribute-reflection.tentative.html` 引用 `html/dom/original-harness.js`、`new-harness.js`、`reflection.js`（`mergeElements`），`68-wptfyi-html-canvas-manual.sh` 补拉。
- `html/infrastructure` `garbageCollect` 缺失，`62-wptfyi-html-infra.sh` 补 `common/gc.js`。

均为幂等补拉，需下一轮 weekly coverage 核验实际恢复量，不改断言。

### 2026-12-30 下一批：CSS testharness 共享 helper / idlharness 资产补齐

CSS 分片产物按失败消息聚类发现跨目录资产缺失（`createDiv/addStyle/addDiv`、`waitForScrollReset/waitForCompositorCommit/waitForScrollEndFallbackToDelayWithoutScrollEvent/waitForAnimationFrames`、`getVideoURI`、`token`、`idl_test`）。对应 `/web-animations/testcommon.js`、`/dom/events/scrolling/scroll_support.js`、`/common/media.js`、`/common/utils.js`、`/common/subset-tests-by-key.js`、`/resources/idlharness.js`、`/resources/webidl2/lib/webidl2.js` 及 CSS/dom/html `interfaces/*.idl`。已在 `35-css-testharness-compat.sh` 与 `41-css-testharness-compat-v2.sh` 幂等补拉（并通过 `goals_fetch_idlharness` 补 19 个 CSS idlharness 依赖面）；需下一轮 weekly coverage 核验实际恢复量，不改断言。

### 2026-12-30 下一批：idlharness 依赖 IDL 补齐

`syntax-dom` 产物中 `html/dom/idlharness.https.html?*` 与 `dom/idlharness.window.js?*` 的 `idl_test setup` 因 `Error fetching /interfaces/mathml-core.idl`、`Error fetching /interfaces/document-load-promises.tentative.idl` 整页失败（html/dom idlharness.https 浏览器分母约 3,981 子测，页面仅 1 条 setup Fail）。已在 `40-html-syntax-compat.sh` 补拉 `interfaces/mathml-core.idl`、在 `fetch-dom-subset.sh` 补拉 `interfaces/document-load-promises.tentative.idl`（幂等）；需下一轮 weekly coverage 核验实际恢复量，不改断言。

### 2026-12-30 快照更新：idlharness / html 资产恢复后 93.32%

run 52657885422（head `118e715a5`）成功发布 `coverage-2026-12-30.json/.md`：全量 **93.32%**（2,136,445 / 2,289,450），文件覆盖 112,031/129,898（86.25%），六片审计 complete/publishable=true、diagnostics=0，账本 23,021/14,165/1,324/7,993/5,627；总缺口 153,005，距 96% 目标还差 **61,427 子测**。本轮恢复：`html/dom` 65,187→71,080（+5,893，mathml-core.idl 解锁 idlharness）、`dom` 1,570→2,843（+1,273，document-load-promises.tentative.idl）、`html/canvas` 3,914→4,279（+365，manual harness 资产）、`html/rendering` 8,925→9,004（+79，common.js）。run 52634166661 的 net-api 变体修复已在此前快照体现：url 6,619→11,521（+4,902）、websockets +382、xhr +19。CSS 共享 helper/idlharness 资产补齐已在 `1f8b8a2b4` 提交，run 52695979128 已核验 93.33%（2,136,799 / 2,289,451），CSS helper 生效但 19 个 CSS idlharness 仍有 3 个依赖缺失：`SVG.idl`（3 页）、`pointerevents.idl`（cssom-view idlharness，浏览器分母 417）、`web-animations.idl`（css-transitions idlharness-2）；已补入 `35/41` 脚本，待下一轮 weekly coverage 核验。

### 2026-12-30 下一批：跨分片共享 helper 资产按证据补齐

**方法**：对 run 52695979128 的 `zw-results-*` 产物（下载覆盖 82/128 个分片，大分片 html-semantics/css-face-c/csp 等未在内）按 `X is not defined` 聚类，再逐用例解析 `<script src>`/`importScripts` 定位定义 X 的文件，经 `ci_discover_shards.py` 映射到该分片实际执行的 fetch 脚本，最后到 pin rev 逐文件核实存在（全部 200）。

**首批返工**：同日先按消息名猜归属提交过一版（gap-batch1/referrer-gen/webcodecs/webrtc 追加 `fetch_raw` 行等），提交前核实发现三类错误并全部撤回：① 这 4 个脚本不 source `goals/lib.sh`，`fetch_raw`/`FAILED_FETCHES` 未定义，`set -u` 下报「未绑定的变量」exit 1，CI `make || warning` 会把 gap-batch1 的 12 个语料面记 0；② webcodecs←media.js、webrtc←gc.js、editing←stash.js、referrer-gen←utils.js、html-semantics←gc.js 等归属在对应语料树里零引用；③ `window_state_context` 实际在 device-sensors 分片而非 timing，`runBfcacheTest` 在 navigation-api/css-v2-face-d 而非 navigation，dynamic-import-credentials 在 syntax-dom 而非 html-semantics。门禁 PASS 只覆盖安全扫描，不检查脚本能否运行。

**修正后的实际改动**（均幂等、不改断言）：

- 引导脚本 `fetch-html-testharness-subset.sh`（全部 122 分片共用，修共享路径）：`common/utils.js`、`common/get-host-info.sub.js`、`common/gc.js`、`common/media.js`、`resources/accesskey.js`——分别对应 preload/csp/navigation-api 的 `token`、cors/csp/css-sizing/rp/trusted-types 的 `get_host_info`、webrtc-GC/cssom 的 `garbageCollect`、html-rendering 的 `getVideoURI`、css-selectors/shadow-dom 的 `pressAccessKey`。本地 FORCE=1 实跑 18 文件 rc=0，5 个新文件落盘并核对符号定义。
- `35-css-testharness-compat.sh`（css-face-a/b、selectors）：`css/css-transitions/support/helper.js`（`waitForAnimationFrames`）、`css/mediaqueries/resources/matchmedia-utils.js`、`css/css-conditional/container-queries/support/cq-testcommon.js`、`html/semantics/popovers/resources/popover-utils.js`、`html/interaction/focus/the-autofocus-attribute/resources/utils.js`。
- `41-css-testharness-compat-v2.sh`（css-v2-face-a/c/d + catch-all-1 的 css-ruby）：同上 transitions helper（face-c 13 页）、`css/css-animations/support/testcommon.js`（`addStyle`/`addDiv`）、`css/css-scroll-snap/support/common.js`、`css/support/inheritance-testcommon.js`。
- `fetch-css-variables-subset.sh`（misc）：`css/support/computed-testcommon.js`、`css/support/interpolation-testcommon.js`、`web-animations/testcommon.js`、`resources/check-layout-th.js`。
- `fetch-device-sensors-subset.sh`：`page-visibility/resources/window_state_context.js`（11 页）。本地 FORCE=1 实跑 rc=0。
- `fetch-gap-batch1-subset.sh`：sparse 模式 + cp 补 `editing/include/editor-test-utils.js`（catch-all-5 input-events 4 页 `EditorTestUtils`）。
- `40-html-syntax-compat.sh`：`dynamic-import-credentials-helper.sub.js`；`25-html-semantics-compat.sh`：仅保留 `common/stringifiers.js`（本地静态核对 2 页引用，无 CI 错误证据）。
- `fetch-webxr-subset.sh`（同轮 `Error fetching /interfaces/*.idl` 聚类）：补 `webgl1`/`webgl2`/`SVG`/`geometry`/`permissions` 5 个依赖 IDL——webxr 6 个 idlharness 页因此各只注册 1 子测（对照 anchors 34/34、hand-input 35/35）。已下载部分其余 `Error fetching` 仅 CSS 的 3 个 IDL（`eb31cca9f` 已修）。
- 35/41 新增的 11 个路径已用 lib.sh `fetch_raw` 实跑全部解析（FAILED_FETCHES=0）。

**明确不补**：`scroll-to-text-fragment/stash.js`（css-contain、html-rendering、editing 的 `fetchResults`）依赖 `/scroll-to-text-fragment/stash.py` 服务端点，runner 文件服务下补了仍 Fail；bfcache `helper.sub.js` 链路还需 RemoteContext/executor 基建且引擎无 bfcache，不属资产缺口；`service-workers/service-worker/resources/test-helpers.sub.js` 仅 2 页且需 SW 注册，留待 SW 专项。

**同轮撤回**：`weekly.yml` 把 reftest shard 4 拆成 4/12+10/12 的改动。此前 9 轮 shard 4 均 6–10 分钟完成，52727900591 的 5400s 卡死发生在 runner/引擎代码与 pinned 语料均未变化的两轮之间，属非确定性挂起；且 `reftest-upstream` 无单案超时，单案挂起即烧光整片预算并产出 0 字节 JSON。拆分不解决问题，记为 runner 健壮性待办（单案超时/挂起定位）。

均需下一轮 weekly coverage 核验实际恢复量。

### 2026-12-30 UNKNOWN 74,752 全量分解（run 52695979128 全部 128 产物 + 三家清单，与快照口径一致：covered 112,033 / uncovered 17,865 文件）

复用 `wptfyi_gap.py` 的 `build_universe`/`merge_zw_results`/`resolve_to_universe` 做文件级 uncovered，再按「本地语料是否存在」与命名形态分桶，逐项核对 runner skip 规则：

| 桶 | 文件 | 子测 | 性质 | 可动性 |
|---|---|---|---|---|
| webdriver/tests（`.py` pytest） | 714 | 10,712 | 独立 WebDriver/Python harness（2026-12-30 立项，见 [wptfyi-webdriver.md](../goal/wptfyi-webdriver.md)） | classic 3,928 首期已接入（`webdriver` shard）；BiDi 6,709 待 BiDi 服务端 |
| 本地语料有、runner 未跑 | 3,825 | 15,392 | **全部是有据可查的能力边界**：iframe/多文档（`url/failure.html` 1,387 含 `<iframe`）、worker/SW/Worklet（csp/gen 120 个 worker 变体 1,120）、`.https`、template/media-elements 目录（html/semantics 453 文件 3,162）、touch testdriver（touch-events 8 文件 827） | 翻回只会 UNKNOWN→FAIL，不涨通过率；归各能力 goal |
| 本地语料无 | 13,279 | 48,601 | 混合：`.https`/SW/query 变体需服务端或 TLS；**`.xht/.xhtml/.svg/.xml` 文档形态与 `.window.html/.worker.html` 变体占大头**（dom/nodes 203、html/dom 150、html/webappapis 129、custom-elements/registries 27 几乎全是这两种形态）；真 plain `.html` 仅 mathml/relations 2 文件（~556） | 见下两条交接 |

**结论**：靠 fetch/配置回收 UNKNOWN 的空间已基本耗尽（剩余干净项 <1k）。到 96% 还差的 61,074 必须主要来自 FAIL 桶（62,200）的引擎修复与下列能力项，不是覆盖恢复。

交接项（量化，归对应 Agent）：
- **XML 文档形态 testharness**（`.xhtml`/`.xml` 约 1,000 + 单文件 1,975；未覆盖的 `.xht`/`.svg` 另有 ~4,000 但多为 reftest，属 reftest 六片计划 skip-list 范围，勿混淆）：`RenderPipeline` 的测试文档装载只有 HTML 解析器（`parse_html_query_view`），reftest 的 `xml_form` 也只是 `xml:lang` 旗标不切解析器；`<script><![CDATA[` 在 HTML 解析下成 SyntaxError。首个目标 `dom/nodes/ParentNode-querySelector-All-xht.xht` **单文件 1,975 子测**，其 HTML 孪生 1975/1975 全过；另需 dom 通道扫 `.xht/.xhtml`。归引擎/DOM。
  - **2026-12-30 runner 侧过渡面已落地**（`testharness_xml_form.rs`）：dom 通道收录 `.xht/.xhtml`，装载前剥离 `<script>` 内 CDATA 定界符（等价 XML 解析器对 script 文本的处理，XML §2.7；仅覆盖「HTML/XML 同 DOM」页，无自闭合非空元素）；`fetch-dom-subset.sh` 模式补 `*.xht`（原漏拉）；非 testharness 的 iframe fixture（`*-content.xht`）不入账。本地实跑 dom/nodes 26 案 73 子测：**Pass 45**（`Document-createProcessingInstruction-xhtml` 12/12 等）、Fail 27——失败均为真实 XML 语义缺口（"Cannot create CDATASection nodes in HTML documents"、`nodeName` 大小写 `"I"`/`"i"`、`lookupPrefix` Illegal invocation、实体子节点 null），由 UNKNOWN 转为带原因的 FAIL，供 DOM Agent 认领。`.html` 路径零变化（变换单元测试恒等；HTML 孪生本地 1975/1975 与 CI 一致）。
  - **1,975 文件仍被第二个阻塞卡住**：其 iframe fixture `ParentNode-querySelector-All-content.xht` 经 `__zw_fetch` 装载后 `contentType=application/xml` 且文档为空（探针实证 0 节点；`.html` fixture 同路径正常填充 14,937 字符）。引擎子文档管线对 XML MIME 走无解析器空路径，需引擎侧重定向到 HTML 解析或接 XML 解析器；该案当前记 1 Fail（`contentDocument.body` null）。
- **按通道展开 `.window.js`/`.worker.html` 变体**：清单精确计 dom/* 33 文件 128 子测、html/webappapis 129 文件 447、custom-elements/registries 27 文件 276，合计约 850（此前估 1–2k 偏高）；分散在 3 个通道、单文件 1–17 子测，ROI 低，暂不做。前提已具备：`run_any_js_window_case` 名字无关可复用，对账脚本已有 `.window.js→.window.html` 映射。
- **已核实非问题**：testharness 通道对 reftest 格式文件记 NotRun（894 个，html/canvas 等），其中 526 个同路径出现在 reftest 结果 → 合并判 conflict 被淘汰（快照 conflict 567）。该 526 路径在清单 `den_subtests=0`（浏览器侧同不计 testharness 子测，reftest 另账），冲突淘汰不丢分子；余 368 不在清单。无需改合并逻辑。
- **CSS 通道 `<meta name=variant>` query 变体展开（2026-12-30 已落地）**：`run_css_corpus_dir` 此前每案只跑基础 URL，而基础 URL 不在 wpt.fyi 清单、不注册测试，css/ 下 13 个基文件的变体 1,686 子测零入账。按 dom 通道 R329 先例用 `case_variants` 展开（基础 URL 有变体时跳过）。本地实跑子测数与 wpt.fyi 逐一精确一致：css-ui `appearance-cssom-001` 2 变体 **341/341**、css-cascade `all-prop-revert-{layer-,}noop` 16 变体 **214/229**、css-sizing responsive-iframe 变体 21/51 → 预计 **+576**；css-text `text-spacing-trim-combinations-001` 10 变体 **0/1,040**（`assert_equals: expected "HF" but got "HH"`——`text-spacing-trim` 属性存在但行首字形裁剪排版行为未实现，CSS Text 4 缺口，归 CSS Agent；由 UNKNOWN 转为带原因 FAIL）。
- **encoding 通道 `// META: variant=` 展开（2026-12-30 已落地）**：`run_encoding_cases` 开 `any_js_variants`（net-api 同款）。本地实跑：`single-byte-decoder.any.js?XMLHttpRequest`/`?TextDecoder` 各 168/168（**+336**，此前只跑基础 URL 无清单映射零入账）；`api-invalid-label` 4 窗口+4 worker 变体 6,842、`textdecoder-fatal-single-byte` 8+8 变体 14,336 逐变体精确映射清单、总数与原 sliced 组兜底一致（全过，无回归）。其余非 CSS query 变体本地可展开的仅 ~670（fetch/h1-parsing 204、websockets/constructor 185、sri 84…），多数需服务端/TLS，低优先级。
- **webdriver harness**：10,712，需专项决策——**2026-12-30 已立项**（用户批准），见 [wptfyi-webdriver.md](../goal/wptfyi-webdriver.md)。MVP 落地：`fetch-webdriver-subset.sh` 拉 pin 语料、`wptfyi_webdriver.py` + pytest 插件 + `zero-webdriver` 服务端、`testharness-webdriver` runner 入口、`webdriver` CI shard（classic 3,928 子测；BiDi 6,709 待 BiDi 服务端）。本地 `get_title/get.py` 7/9 通过、服务端响应头补 `Cache-Control: no-cache`（WPT `assert_response_headers` 硬断言）。
- 上一节 `url/failure.html`、html/semantics 434 文件等已核实为既有 skip 规则（iframe/worker/目录），**不要**当作配置缺口去翻。

### 2026-12-30 快照更新：分片资产/IDL 补齐后 93.39%（run 52753502921，head `59e441e5b`）

run 52753502921 全部成功（131 success / 6 skipped），aggregate 发布新 `coverage-2026-12-30.json/.md`（`e40698ea2`）：全量 **93.39%**（2,138,023 / 2,289,453），文件覆盖 112,032/129,898（86.25%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,055/14,174/1,329/8,015/5,593（plan 28,648 收齐），conflict 568；较上一轮 **+1,224 子测**（组增 +1,317 / 回退 -19，均按覆盖恢复记账，非引擎改进）。

主要恢复：`webxr` +642（webxr 316 / layers 145 / hit-test 57 / depth-sensing 54 / dom-overlay 41 / light-estimation 29，依赖 IDL 补齐生效）、`webcodecs` +212、`preload` +64、`input-events` +51、`wasm/webapi` +48、`domparsing` +42、`html/canvas` +31、`html/infrastructure` +29、`css/css-variables` +28、`css/css-masking` +28、`css/css-logical` +10、`html/semantics` +12 等；回退 9 组共 -19（最大 `css/css-borders` -6，属环境波动量级）。距 96% 还差 **59,851 子测**。


### 2026-12-30 快照更新：WebDriver classic 首次入账 + 变体展开 93.43%（run 52785042781，head `fe0e9386b`）

run 52785042781 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-30.json/.md`（`6531c6d4f`）：全量 **93.43%**（2,139,147 / 2,289,453），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,047/14,177/1,331/8,003/5,601，conflict 567；较上一轮 **+1,124 子测**（组增 +1,194 / 回退 -70）。

主要恢复：`webdriver/tests` **+355（255 文件首次入账**：classic 3,914 子测，其余 3,559 为服务端能力缺口）；`css/css-ui` +341（`appearance-cssom-001` 2 变体 341/341）；`encoding` +336（`single-byte-decoder` 2 变体 336/336）；`dom/nodes` +84（XML 形态 `.xht/.xhtml` 入扫）；`sanitizer-api` +22、`css/css-sizing` +15、`css/css-values` +15、`html/semantics` +8、`html/rendering` +5、`shadow-dom` +4、`custom-elements` +3 等。回退：`html/infrastructure` -47（仅 `messagechannel.any.worker.js` 98→51，1 案 Timeout 86 unreported——两轮间无相关 runner 改动，worker 超时 flake），`css/css-borders` -8、`css/css-fonts` -6、`css/css-transitions` -4 等 -23。

同轮产物发现：`css/css-cascade/all-prop-revert-*` 16 个变体在 `css-v2-face-b` 缺 `html/resources/common.js`（`HTML5_ELEMENTS is not defined`，每例仅 1 子测 0 通过；本地有该 helper 时 14-15/15）。已将 `html/resources/common.js` 加入 `35/41` CSS 共享 helper 循环，预计下一轮 +约 214。


### 2026-12-30 快照更新：WebDriver capabilities/多窗口 + common.js 后 93.47%（run 52823055464，head `db05aef96`）

run 52823055464 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-30.json/.md`（`c712def44`）：全量 **93.47%**（2,139,843 / 2,289,450），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 22,987/14,118/1,319/8,011/5,661，conflict 567；较上一轮 **+696 子测**（组增 +738 / 回退 -42）。

主要恢复：`webdriver/tests` **355 → 776（+421**：New Session capabilities 360/369 + 多窗口 `window/new`/切换/关闭 的 closed_window 系列）；`css/css-cascade` **231 → 445（+214**：`html/resources/common.js` 的 `HTML5_ELEMENTS` 使 16 变体 14-15/15 通过）；`html/infrastructure` 659 → 716（+57，上一轮 worker 超时 flake 恢复）；`css/css-shadow` +16、`webrtc` +13、`shadow-dom` +12 等。回退：`css/css-values` -17、`css/css-position` -10、`css/css-borders` -5、`webcodecs` -3 等 -42（环境波动量级）。距 96% 还差 **58,029 子测**。

本轮未含 `3d6594598`（参数校验 + element_clear）+ `272b9c5aa`（脚本引用参数校验）：本地 full classic **944 / 3,914**（339 文件通过率口径；较上轮本地 776 +168，与预期 +165 一致）。


### 2026-12-31 快照：93.47%（run 52851853986，head `b4407217e`；`coverage-2026-12-31`）

run 52851853986 全部成功（132 success / 6 skipped），aggregate 发布新日期快照 `coverage-2026-12-31.json/.md`（`97bdefd66`）：全量 **93.47%**（2,139,991 / 2,289,452），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,051/14,176/1,332/8,008/5,597，conflict 567；较上一轮（93.47% 近似，2,139,843/2,289,450）**+148 子测**（组增 +195 / 回退 -47，分母 +2）。

恢复：`webdriver/tests` **776 → 944（+168**，与本地 full classic 一致：`3d6594598` 参数校验/element_clear +125 与 `272b9c5aa` 脚本引用参数校验 +40 的 CI 实证）；`css/css-position` +10、`css/css-animations` +4、`webcodecs` +3、`html/semantics` +3、`css/css-transitions` +3 等。回退：`shadow-dom` -12、`input-events` -10、`webrtc` -9、`css/css-borders` -6 等 -47（波动量级）。距 96% 还差 **57,882 子测**。


### 2026-12-31 快照：93.47%（run 52875504519，head `43086371d`）

run 52875504519 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-31.json/.md`（`b4614e2e0`）：全量 **93.47%**（2,140,015 / 2,289,452），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,032/14,158/1,327/8,008/5,616，conflict 567；较上一轮 **+24 子测**（组增 +93 / 回退 -69，分母不变）。

`webdriver/tests` **944 → 972（+28**：脚本参数 `AutomationValue::Element` 元素引用解析在 CI 生效，超出本地定向抽样 +19）；回升：`shadow-dom` +12、`webrtc` +10、`input-events` +10、`mediacapture-record/MediaRecorder-stop...?mimeType=video` +9、`css/css-borders` +7、`css/css-fonts` +6 等；回退 -69 分散为环境波动。距 96% 还差 **57,858 子测**。WebDriver classic 现状：255 文件 / 3,914 子测中 **972 Pass**（残余：frame 297、actions 232、shadow 171、webauthn 95、cookie 84、alert/user_prompts 780、file_upload 与脚本元素返回等更深能力）。


### 2026-12-31 快照：93.47%（run 52901621927，head `256810376`）

run 52901621927 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-31.json/.md`（`98f4b4425`）：全量 **93.47%**（2,140,040 / 2,289,454），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,049/14,181/1,324/8,008/5,599，conflict 567；较上一轮 **+25 子测**（组增 +73 / 回退 -48，分母 +2）。

`webdriver/tests` **972 → 991（+19**：点击事件携带 W3C in-view center `client_x/client_y`，超本地 center_point 0→11/11 的预期）；`webcodecs` +19、`css/css-values` +19、`css/css-borders` +10 等回升；回退 -48 分散。本轮同时含并行 Agent 的 selection 优化（`ea2688125`）。距 96% 还差 **57,835 子测**；WebDriver classic 当前 991 / 3,914。

### 2026-12-31 快照：93.47%（run 52948415107，head `3d73da51a`；后续提交待下一轮）

run 52948415107 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-31.json/.md`（`5b09a2d31`）：全量 **93.47%**（2,140,055 / 2,289,452），文件覆盖 112,407/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,035/14,162/1,325/8,008/5,613，conflict 566；较上一轮 **+15 子测**（组增 +113 / 回退 -98，分母 -2）。

`webdriver/tests` **991 → 1,049（+58**：ExecuteScript/ExecuteAsyncScript Promise 与元素/集合结果序列化、Element Click 指针事件序列与 button/buttons、Set Timeouts null、status ready、Get Active Element、file input 校验等）；回升 `webrtc` +12、`sanitizer-api` +12、`html/semantics` +12、`html/infrastructure` +7 等；回退 `input-events` -44、`webcodecs` -16、`css/css-borders` -13、`shadow-dom` -12 等。距 96% 还差 **57,818 子测**。下一轮 run 52978740870（head `5b09a2d31`，包含本轮后续 WebDriver 全部提交：`window/frame` 引用、file_upload、Element Clear 事件/contenteditable、Element Click 可交互/OPTION 选择、Send Keys 可交互等）已排队。

### 2026-12-31 快照：93.50%（run 53007914374，head `2fc6920fc`）

run 53007914374 全部成功（132 success / 6 skipped），aggregate 发布 `coverage-2026-12-31.json/.md`（`d7b726716`）：全量 **93.50%**（2,140,666 / 2,289,452），文件覆盖 112,406/129,898（86.53%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,050/14,174/1,328/8,010/5,598，conflict 567；较上一轮 **+611 子测**（分母相同）。

`webdriver/tests` **1,049 → 1,649（+600**：Window/Frame 引用、file_upload、Element Clear/Click/Send Keys 增强、Actions 参数校验及路由全量入账，与本地 full classic 1,647 基本一致、CI 顺序下 2 个 null_response_value 通过）；回升 `input-events` +44、`html/rendering` +7、`webcodecs` +6 等；回退 `sanitizer-api` -13、`html/infrastructure` -12、`webrtc` -11、`html/semantics` -10 等（环境波动）。距 96% 还差 **57,207 子测**；WebDriver classic 当前 **1,649 / 3,914**。

本轮同时修复 reftest 分片超时：run 52978740870 因 shard 4 在 90min 时 4880/4883 案被杀导致整轮 cancelled；`2fc6920fc` 将六片 job timeout-minutes 提至 130、test-guard time-limit 提至 7200s 后，本轮六片审计 complete/publishable=true。

### 2027-01-01 快照：93.56%（run 53114165366，head `865004f0a`）

run 53114165366 全部成功，aggregate 发布 `coverage-2027-01-01.json/.md`（`18360b08e`）：全量 **93.56%**（2,142,120 / 2,289,452），文件覆盖 112,406/129,898（86.53%），双排除 937,686/1,082,939（86.59%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 22,977/14,116/1,329/7,997/5,671，conflict 567；较上一轮 **+1,454 子测**（分母相同）。`webdriver/tests` **1,782 → 3,113（+1,331**：本轮集中补齐 WebAuthn、定位策略/隐式等待/元素状态、未处理提示与 alert、元素/ShadowRoot 起始查找、Cookie、computedlabel/computedrole 与 window 状态响应、提示豁免等；全量 local classic 完整运行 3,041/3,914，CI 顺序下 3,113），其余回升/回退以聚合快照为准。距 96% 还差 **55,753 子测**。下一轮 run 53133448239 已在最新 `main`（head `18360b08e`，含最后 `9d77b9891` 的提示豁免与 ShadowRoot 参数引用修复）触发，排队中。


### 2027-01-02 快照：93.57%（run 53133448239，head `18360b08e`）

run 53133448239 全部成功，aggregate 发布 `coverage-2027-01-01.json/.md`（`2d839c6be`）：全量 **93.57%**（2,142,193 / 2,289,452），文件覆盖 112,406/129,898（86.53%），双排除 937,759/1,082,939（86.59%），六片审计 complete/publishable=true、diagnostics=0，reftest ledger 23,019/14,155/1,330/7,999/5,629，conflict 567；较上一轮 **+73 子测**（分母相同）。`webdriver/tests` **3,113 → 3,122（+9）**；其余回升/回退以聚合快照为准。距 96% 还差 **55,681 子测**。

后续已推送 main 的 WebDriver 服务端提交（`35ee51323` Actions 实际执行、`b9fa31fa7` 指针/触摸属性与 shadow 元素解析、`444a02222` 窗口状态恢复与元素截图、`8d83b456e` Print 校验与 PDF）已完成本地定向实测；run 53153813408（head `2d839c6be`）运行中，随后在最新 main 触发下一轮 coverage 核验。

### 2027-01-02 增量修复（待下一轮 coverage 快照）

WebDriver classic 侧已推送一组修复：iframe 上下文切换与嵌套帧交互、Back/Forward 历史与帧历史遍历、ExecuteScript 节点/引用失效校验、链接点击帧目标与 `window.open()`、历史页面 `pagehide` 快照恢复、导航重置元素收养表、关闭帧元素端点错误码、连续用户提示队列。本地定向通过 `back/back.py` 14/14、`forward/forward.py` 15/15、`element_click/navigate.py` 16/16、`element_click/click.py` 11/11、`execute_script/` 171/172、`get_computed_label/iframe.py` 8/8、`get_computed_role/iframe.py` 6/6；`element_click/` 111/122。run `53173730311` 已完成并更新 `coverage-2027-01-01.json/.md`：全量 **93.57%**（2,142,337 / 2,289,453），`webdriver/tests` **3,123 → 3,615（+492）**，六片审计 complete/publishable=true。已在最新 `main`（head `14394b741`，含上述全部修复）触发 run `53246810188` 做下一轮 coverage 核验。
