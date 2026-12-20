# ZeroWeb Wasm 语料完整性专项核验与渐进修复方案

日期：2026-12-20（Asia/Shanghai）

范围：指定提交、当前 main 的 Wasm 导入与执行调用链、固定 WPT 语料、离线功能夹具。

交付性质：研究文档与参考附件入库；实现补丁尚未应用，P0–P4 均待实施。本次文档更新没有修改导入脚本或 runner，没有构建或运行浏览器。此前离线夹具的结果与版本锚保留在第 6–7 节，不作为本轮重新执行的记录。

## 并行实施入口

本方案用于后续实施参考。先读本节与第 1.1 节的版本锚，再按第 7.3 节推进；本次提交不代表问题已经修复。

| 接手事项 | 当前状态与下一步 |
|---|---|
| 当前源码 | 提交文档前复核 `d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c`；两个目标文件与原始补丁基线字节一致，三个核心问题仍在 |
| P0 最小修复 | [独立 diff](wasm-corpus-integrity-2026-12-20/zeroweb-wasm-corpus-minimal-2026-12-20.diff) 与附录 A 相同；仅供审阅，应用前重新核对目标文件，之后补 Rust 编译和真实宿主 smoke |
| P1 清单与锁 | [静态 inventory](wasm-corpus-integrity-2026-12-20/zeroweb-wasm-pinned-inventory-2026-12-20.json) 保留 `complete_integrity_lock=false`；补齐共享资产摘要、生成关系和完整性校验后才能作为发布锁 |
| P2–P3 接线 | 独立语料 generation、原子发布、直接 CLI 预检、严格环境/query 分派与结果恰集校验，均为设计待实施 |
| P4 成绩解释 | 固定源码、二进制、语料与 scope 后，对共同子测试集合独立复验；新增覆盖、infra 修复与浏览器行为改善分别记账 |

入口源码为 [fetch-wasm-subset.sh](../../tests/wpt-runner/scripts/fetch-wasm-subset.sh) 与 [testharness.rs](../../tests/wpt-runner/src/testharness.rs)，门禁接入参考 [WPT 绑定门禁](../engineering/wpt-binding-gate.md)。接手 agent 应先检查当前 main 是否已经有其他并行修改，再认领一个阶段；不要直接把 133 个静态计划键写成实跑成绩，也不要把本次文档发布登记为 P0 完成。

## 1. 结论

**三个重点问题仍在当前 main：WPT_SOURCE 导入遗漏公共资产和版本验证，四哨兵不足以证明语料完整，runner 的部分读取错误会让用例从结果中消失。** 本次分别以精确源码核对、上游依赖链检查和离线 shell 夹具确认。

同时必须保留四项限定：

1. 2170 Pass、0 Timeout、IDL 91/91 和相对 1755 的 +415，来自指定提交说明，不是本次重跑结果。该提交仅修改导入脚本和 runner；它还改变 WPT revision、源集合与环境变体的覆盖集合，不能用通过数增量证明浏览器兼容性提升。[S1]
2. 缺资源不是一律静默：顶层 testharness.js 和 window 的 META support 读取失败已有显式 Fail；worker support 失败会生成异常；main 已拒绝整个结果集为空。实际缺口是部分漏项，而不是所有 I/O 都吞错。[S3][S4][S5]
3. 固定上游的 98 个候选源没有 query variant 声明，也没有 worker-only 源。query 展开和 window 分派问题属于必须补测的未来契约，不是本 pin 已证实的漏测。
4. 本报告给出保守的 P0 最小补丁：取消不可信快取、统一导入、固定提交对象、显式读取错误。完整摘要锁、原子发布、runner 预检和三层对账属于下一步设计，不能把 P0 称为完整门禁实现。

### 1.1 版本与证据锚

| 对象 | 固定值与核验 |
|---|---|
| 用户指定提交 | e7448967f17ae78d020a5985d88bc2be17c43ce2 |
| 初次读取／补丁基线 | 7ca66e4434d554fd2e25b61bcb7b8798ca62bd62，提交时间 2026-12-20 17:14:44 +08:00 |
| 首次研究交付前复核 | 85908e59a26fe5c287b5369abab8323896b35b06，提交时间 2026-12-20 17:28:15 +08:00；两个目标文件与上述补丁基线逐字节一致 |
| 文档入库前 main 复核 | d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c，提交时间 2026-12-20 17:48:12 +08:00；两份目标文件 Git blob 与原始基线相同，旧结论仍适用；本轮未重跑离线夹具 |
| 并行提交整合基线 | b4d49f13b3a027a32f23b67fb25f11b61b305948；整合期间 main 新增 CSS 研究入口，已保留；两个目标文件与 d0d4ba08 及原始补丁基线仍相同 |
| 上游 WPT revision | c154e12b61df783fb65da501f1b414c4a35db3bb |
| fetch 脚本 Git blob | f10397da0d0023f711f2c4005f1acc95d8e3c249，与指定提交相同 |
| 最新 testharness.rs Git blob | 7b082675a1d122789ae1eb84c6912831f9cabb59 |
| 相关 Wasm 代码是否后续已修 | wasm_jsapi_case_skipped 与 run_wasm_cases 的代码块和 e744896 完全相同 |
| WPT wasm/jsapi 子树 | e0cb7dfa1b14b754f9ba5a34c2cbf2c2c557d22e |
| 本地源码证据 | 首批 19 份快照逐一重算 Git blob，均与固定 main 的树记录一致 |
| 上游候选证据 | 98 份候选文本重算 Git blob，均与固定上游子树记录一致 |

“最新”限于本表明确记录的复核时点。文档入库前核对两个 Git blob，与原始快照重算值一致；这不是重跑测试。补丁、静态 inventory 与既有离线结果仍绑定初次读取的 7ca66e44 基线，不因文档更新而改写来源身份；后续实施应重新核对目标文件是否发生并行变更。行号均基于原始固定 main。[S2][S3][S19][S20]

## 2. 核验发现与反证

### F1：本地与远端导入不是同一份资产契约——确认，优先级高

fetch-wasm-subset.sh 第 22–28 行的 WPT_SOURCE 分支仅复制整个 wasm/jsapi 目录及 resources/testharness.js、testharnessreport.js，然后直接成功退出。它没有执行远端分支第 65–86 行的公共资产复制，也没有生成 WebIDLParser 别名。[S2]

这里要区分两种“资源”：wasm/jsapi 内部资源会随目录一起复制；缺的是目录之外的公共资源和额外接口文件。

| 目标资产 | WPT_SOURCE | 远端分支 | 当前依赖证据 |
|---|---|---|---|
| wasm/jsapi/** | 复制 | 复制 | 用例及目录内辅助脚本 |
| 两份 testharness 脚本 | 复制 | 复制 | 已有基本 harness |
| resources/idlharness.js | 不复制 | 复制 | IDL 用例 META 直接依赖 |
| resources/webidl2/lib/webidl2.js | 不复制 | 复制 | parser 原始 bundle |
| resources/WebIDLParser.js | 不生成 | 从 bundle 复制生成 | IDL 用例 META 直接依赖，上游服务器 rewrite 的离线物化 |
| wasm/resources/** | 不复制 | 目录存在时复制 | load_wasm.js 为 IDL 用例直接依赖 |
| wasm/incrementer.wasm | 不复制 | 文件存在时复制 | load_wasm.js 动态 fetch |
| interfaces/wasm-js-api.idl | 不复制 | 文件存在时复制 | 当前 IDL 用例直接读取 |
| 其余四份 IDL：wasm-web-api、html、dom、webidl | 不复制 | 文件存在时复制 | 现有导入契约资产；未证明本 IDL 用例会读取 |
| common/gc.js | 不复制 | 文件存在时复制 | 现有导入契约资产；已读候选与辅助脚本中未发现引用 |

离线合成源包含全部上述文件，原脚本仍以退出码 0 完成，缺少表中对应的 11 个目标路径。11 是该夹具的精确缺件数，不是对真实完整目录所有资源文件数量的估计。证据见包内 fetch-audit/offline_fetch_audit_results.json 和 offline_fetch_regression_results.json。

实际 IDL 依赖链为：

~~~text
idlharness.any.js
  META -> WebIDLParser.js -> 固定 webidl2 bundle 的别名
  META -> idlharness.js
            idl_test(['wasm-js-api'], [])
            -> fetch_spec -> /interfaces/wasm-js-api.idl
  META -> ../resources/load_wasm.js
            createWasmModule -> /wasm/incrementer.wasm
~~~

固定上游 idlharness.js 的 idl_test 只对 srcs.concat(deps) 调用 fetch_spec；内部依赖分析处理已经传入的 AST，没有自动下载另外四份 IDL。已核对的 ZeroWeb runner 文件没有重写 idl_test/fetch_spec 或额外加入这些依赖。这个限定避免把“导入契约缺件”夸大成“每一项都已造成具体 IDL 失败”。[S6][S7][S8]

固定上游 tools/serve/serve.py 第 893 行把 /resources/WebIDLParser.js rewrite 到 /resources/webidl2/lib/webidl2.js。因此离线复制有明确依据；正式清单应记录 source、output、copy-bytes 变换及两个文件的摘要相等关系。[S9]

### F2：版本锁定只覆盖远端获取，本地路径及缓存没有版本证明——确认，优先级高

指定提交删除了原 fetch_from_checkout 中的 HEAD == WPT_REV 检查。当前本地分支连 Git 仓库都不要求；离线夹具中没有 .git 的目录也会成功。更重要的是，四哨兵快取发生在 WPT_SOURCE 判断之前，四个目标文件存在时，连无效本地 source 都不会检查。[S1][S2]

只恢复 HEAD 检查仍不够：HEAD 相同但 working tree 有 dirty 文件、未跟踪的新用例，cp -R 仍会导入它们。因此 P0 选择明确的契约：WPT_SOURCE 提供固定提交的对象，按该提交 git archive 导出，不消费 working tree 改动。需要自定义实验语料时，使用独立 experimental corpus 标识与目录，不能继续把产物标成纯净固定上游。

### F3：四哨兵是存在性提示，不是完整性门禁——确认，优先级高

第 13–19 行仅判断四个文件非空以及 FORCE != 1。它不证明：

- testharness.js、任一非哨兵用例或公共依赖存在；
- 字节对应声明的 WPT revision；
- 上次导入完整完成；
- 没有旧版本多余用例；
- 与其他 suite 共享的 resources/interfaces 未被换成其他版本。[S2]

已实跑的旧版夹具包括：只放四个非空文件且缺 harness，仍返回成功；强制导入中途 cp 失败，随后因旧四哨兵仍在而返回成功；FORCE=1 本地复制后额外 obsolete.any.js 仍保留。最后一种会被目录扫描吸收，改变实际执行集合。

反证：set -euo pipefail 有效，Git fetch 的模拟退出码 17 会传递出来，缺少必需 cp 源也会失败。因此问题不是 shell 完全忽略获取错误，而是完成条件没有完整资产依据。

### F4：runner 三个位置静默漏项——源码确认，优先级高

当前真实入口为 Makefile 的 testharness-wasm → fetch-wpt-wasm → CLI cmd_testharness_wasm → run_wasm_cases。直接运行 CLI 则可以绕过 Makefile 的 fetch。Wasm 分支自行递归扫描，并没有使用通用 corpus 收集器。[S3][S4][S10]

| 位置 | 现行为 | 影响与已有保护 |
|---|---|---|
| testharness.rs:2750 | read_dir 失败后 continue | 整个目录子树不进入执行集合 |
| :2753 | entries.flatten() | 目录项错误被丢弃 |
| :2774 | 用例源读取失败后 continue | 该源及本应产生的环境分支不进入结果 |
| :2728 | testharness.js 失败返回 Fail | 已有保护，不能重复当作静默问题 |
| :4902–4928 | META support 失败返回 load support Fail | window 已有保护 |
| testharness_workers.rs 的 synthesize_any_worker_source | support 读失败生成 throw | 有错误信号；最终状态需引擎执行确认 |
| main.rs:1452–1478 | 非 Pass 或 cases 为空即失败 | 全空假成功已被挡住，部分漏项仍可能通过 |

此外，.any.worker.js 是虚拟路由，由加载器映射到磁盘 .any.js；不需要导入一份同名生成文件。read_corpus_to_string 先 fs::read，然后做 HTML/BOM/lossy 解码，所以非法 UTF-8 不应被用作 I/O 失败测试。[S3][S5][S11]

P0 将三处错误改为可见 Fail；但“文件在枚举之前已经被删除”不会产生任何 read 错误，只有独立期望清单才能发现。

### F5：在线分支仍允许部分声明资产缺席——条件行为确认

远端分支把 wasm/resources、incrementer、五份 IDL 和 gc 文件的存在作为可选复制条件。用本地 Git acquisition stub 模拟缺件时，原脚本会声明成功并留下足够的四哨兵供下一次命中。**这仅证明条件分支行为，不证明真实 c154 上游缺少这些文件。** P0 把既有导入契约内的这些路径统一列为必需项；将来若要缩小资产集，应以依赖证据改清单，而不是依靠静默跳过。

## 3. 静态语料与执行计划对账

### 3.1 三种数量不能混用

| 层级 | 当前固定输入的数量 | 含义 |
|---|---:|---|
| wasm/jsapi 文件树 | 155 | 全部 blob，包含辅助脚本、配置、二进制等 |
| 扫描后缀候选 | 98 | 84 个 .any.js + 14 个 .html；没有 .window.js |
| 当前谓词跳过 | 31 | custom-descriptors 2、esm-integration 16、functions 顶层 3、functions/resources HTML 10 |
| 当前选中源 | 67 | 66 个 .any.js + 1 HTML |
| 静态计划执行键 | 133 | 66 × window/dedicatedworker + 1 HTML，前提为完整可读且无 filter |
| query variant 声明源 | 0 | 98 份候选均已读取并检查 |

这里的 98 不是 98 个实际执行用例；31 中有 10 个本来属于辅助 HTML，不能全叫未支持测试。当前唯一选中 HTML 是 proto-from-ctor-realm.html；其 iframe 不满足现有 window.open/SharedWorker 排除条件，不能沿用旧注释说它已跳过。

这些数量来自固定树和实际谓词的静态推导，未执行 ZeroWeb，也未完整运行 wpt manifest。[S13][S18]附带 pinned-inventory 显式标记 complete_integrity_lock=false：它可用于审阅和生成计划，还缺共享资产的完整逐文件摘要锁。

### 3.2 环境与 URL 要显式记录

WPT 的 .any.js 缺省生成 window 与 dedicatedworker。global=worker 展开为 dedicated、shared、service 三类 worker；jsshell 与浏览器页面是不同执行环境。当前 exception/basic.tentative.any.js 声明 window,worker,jsshell，runner 只跑 window 和 dedicatedworker，其余环境应记为范围外。[S12][S13]

在选中源上，还有 65 个 jsshell、1 个 sharedworker 和 1 个 serviceworker 变体未纳入当前执行范围。不要偷偷加进浏览器通过率分母，也不要从清单里无声消失。

| 源 | 环境 | 当前 runner key | WPT canonical URL |
|---|---|---|---|
| x.any.js | window | x.any.js | /x.any.html |
| x.any.js | dedicatedworker | x.any.worker.js | /x.any.worker.html |
| x.window.js | window | x.window.js | /x.window.html |
| x.html | window | x.html | /x.html |

**特别注意：上游同名 /x.any.js 可表示 jsshell，而当前 runner 的 x.any.js 表示 window 结果。** 正式对账必须使用清单中的环境映射，不能把内部 key 原样提交给 wpt.fyi，也不能在 window 缺失时拿 worker 结果代替。

现有 wptfyi_gap.py 的变体规则有 .any.js → window、worker 候选回退；它适合旧数据容错匹配，不能充当本次严格的环境覆盖证明。未来 query 映射需先拆 URL path 与 query，再按环境转换后缀，原样保留 query。[S14]

### 3.3 query 的未来规则与本次事实分开

当前 Wasm 分支没有调用 case_meta_variants/case_variants，window 分派也没有像通用 runner 那样先检查 META global。当前 pin 的已选源恰好都有 window 和 dedicatedworker，且无 query 声明，因此不能宣布本 pin 因这些实现缺口已漏掉某个具体 query 或多跑某个 worker-only 源。

新清单与未来枚举实现应遵循：无声明时只有基础 URL；有 variant 声明时只生成所声明后缀；显式空串也是合法 variant，不能过滤掉；环境集合与 query 集合做组合；unsupported 环境保留排除理由；重复 canonical URL 拒绝。官方 WPT 文档说明 variant 后缀会附加到实际测试 URL。[S12]

## 4. 统一语料清单设计

### 4.1 单一来源，三层数据，两个独立证明

建议新增受版本控制的 wasm-jsapi.lock.json，和对应的生成/校验工具。清单生成器读取固定上游 Git tree 与同 pin 的 WPT metadata/manifest 逻辑，再叠加 ZeroWeb 明确的支持范围；fetch、runner 枚举和 CI 计划都消费同一份已审阅输出。读取实际待测目录只能用于验证，不能反过来定义“应该有哪些文件”。

| 部分 | 必需字段与职责 |
|---|---|
| 身份 | schema_version、suite、WPT repo/revision、上游树、生成器版本、选择策略版本/摘要 |
| assets | 相对路径、来源路径、Git blob、size_bytes、原始字节 SHA-256、角色、生成关系 |
| source_cases | 源路径、类型、META globals、URL 变体后缀（?query 或 #fragment）、timeout、依赖、选中/排除及原因 |
| cases | source_path、environment、url_suffix、runner_key、upstream_url、required_assets |
| 计划摘要 | asset_set_id、case_set_id、policy_id、全部锁文件摘要 |
| 运行回执 | lock_id、实际语料摘要、runner/source/feature 身份、filter、scheduled cases、结果键集合、infra 状态 |

两个证明分别是：

- **上游纯净性与完整性**：实际资产集合和字节是否等于已审阅的固定锁。
- **执行与归因**：结果是否覆盖独立计划，并绑定到那份语料和真实二进制。

现有 binding gate 已实现第二部分的大量机制，不能重复造一个平行体系；它对实际目录算 corpus_id，并不自动证明这个目录等于完整固定上游。[S15][S16]

### 4.2 资产集合与依赖闭包

至少把现有完整导入契约统一为：wasm/jsapi/**、wasm/resources/**、wasm/incrementer.wasm、两份 harness、idlharness、webidl2 bundle、五份 IDL、common/gc.js，以及 WebIDLParser 输出别名。

清单逐文件展开后，目录通配符只保留为生成策略，不作为运行期完整性依据。依赖发现需覆盖 META script、HTML script/src、IDL srcs/deps、动态 fetch/importScripts、二进制、.headers/.sub 等影响运行的资源；静态提取无法证明动态引用闭包的部分应有明确声明与运行访问记录，不能声称 grep 已证明所有动态依赖。

普通资源允许合法 0 字节，不能把统一 test -s 当校验器；文件大小和摘要必须与锁匹配。P0 现有必需单文件在固定 pin 下均非空，其检查不应被泛化为正式清单规则。所有匹配都使用原始字节，不用 decode 后文本计算摘要。

WebIDLParser 清单记录如下关系，实际摘要由固定源生成，不能把示例占位值当有效锁：

~~~json
{
  "path": "resources/WebIDLParser.js",
  "role": "generated-alias",
  "source_path": "resources/webidl2/lib/webidl2.js",
  "transform": "copy-bytes",
  "require_same_digest_as_source": true
}
~~~

### 4.3 版本、缓存与发布

采用独立语料根，如 wpt-cache/wasm-jsapi/<revision>/<lock-id>/，其内部仍保留 resources、interfaces、common、wasm 的完整层级。共享 wpt-data 的其他 suite 可以继续使用自己的版本；通过现有 CLI --wpt-data 把本 suite 指向选定根。

原因不是假设发生了覆盖，而是源码确实存在不同 pin：goals/lib.sh 默认仍是 315976…，32-wasm-compat 又对 proposals 单独切换 c154…；共享资源路径没有天然的版本隔离。[S17]

导入过程按以下顺序：

1. 解析并核对受审阅锁；WPT_SOURCE 与远端只负责获取同一 pin 的对象。
2. 导出到同文件系统下的新 stage，生成 alias，严格检查 expected assets == actual assets。
3. 对每份原始字节检查 size/hash，对扫描根检查未声明文件；本地探针置于独立根，不在原目录自动删除。
4. 验证 source/variant 集合与清单一致，最后写入完成回执。
5. 发布新的不可变 generation；单写入者控制发布，读者在启动时固定实际 generation 路径。
6. runner 在直接 CLI 入口也做预检；验证成功后执行，批次结束复核语料未漂移。

快取命中条件应是同 lock_id、同完整文件集合、摘要验证通过。四哨兵或仅 revision 标记可用于诊断，但不能授权跳过校验。若后续为大语料引入快速校验模式，应明确它的保证范围；本 suite 先测实际校验耗时，再决定优化，不编造毫秒级收益。

纯 --verify 必须不联网、不修改目录；真正 offline 导入发现缺对象时明确失败。P0 的 WPT_SOURCE 如果是缺 blob 的 partial clone，Git 仍可能 lazy fetch，因此 P0 只在对象已完整缓存的前提下能离线导入。

## 5. 覆盖对账、现有门禁接入与指标

### 5.1 集合规则

令 U 为固定上游浏览器测试变体集合，X 为有理由的排除集合，F 为被 filter 排除集合，P 为本轮调度集合，R 为本轮结果 case 集合：

~~~text
U = X ⊔ F ⊔ P
R = P
~~~

jsshell 单独记账，不属于这里的浏览器集合 U，也不纳入浏览器排除集合 X。这里 ⊔ 表示互不重叠的并集。对 asset 和源候选也分别做集合等式。只校验数量不够：删除一页并增加另一页可以保持数量不变；缺 window 却重复 worker 也可能保持总数。

每个预定 case 要有完成状态。infra error 不得从 P 删除；超时、启动失败、读取失败都留下诊断，标记本轮覆盖不完整，禁止更新正式趋势。长期可新增独立 infra_errors sidecar/结构化状态；P0 暂时复用 Fail，聚合侧必须先判断语料与运行有效性，不能把合成 load Fail 计算成浏览器兼容性下降。

### 5.2 接入 binding gate

保留 scripts/zeroweb_binding_gate.py 与 Make 的 build → batch → verify 流程：

1. 先执行 corpus lock verification。
2. 从受审阅清单生成 expected_cases；附带的 133 键静态计划可作为当前范围的审阅起点。
3. 对动态 subtest 保留独立 expected_keys。它必须来自批准的参考注册清单/固定源码或经审阅的可信采集，不能从本轮结果反推。
4. 冻结实际语料与源码，记录 lock_id 到计划来源材料；现有 corpus_id 继续绑定实际字节。
5. 执行整批并用既有 check_results 精确核对 cases、子测、重复项、退出码。
6. 两个门禁都通过后才允许发布趋势；Fail 可以是完整有效的行为结果，BOUND 仍不代表兼容性验收通过。

现有 check_results 的 complete 依据是没有 Timeout/NotRun，并没有独立的 harness 完成事件字段。因此新增语料/执行回执还应记录 harness 终态与 infra 错误；这项契约不能说成现有工具已经支持。

本次直接调用固定 main 的 check_results，配合 133 个静态计划键及合成子测，验证了 8 个检查：完整结果接受，缺单案、重复案、缺子测、多余案、全丢 dedicatedworker、空结果、退出码矛盾均拒绝。它证明复用现有检查器可行，不是 133 个真实 WPT 通过。

### 5.3 新增覆盖与兼容性提升分账

至少同时发布三组指标：

| 指标 | 定义与解释 |
|---|---|
| 资产/计划完整性 | 预期与实际缺失、额外、摘要不符、scheduled/finished、infra error |
| 覆盖变化 | 新增源、环境、query、子测，以及移除/排除原因 |
| 同口径兼容性 | 相同语料/依赖/runner 策略/feature/环境下，共同子测键的 Fail→Pass 和 Pass→Fail |

新增覆盖中的 Pass 表示新测到已有能力，不自动等于新实现能力。若换了 harness 或 WPT pin，即使源路径和子测名相同，也要检查源与依赖字节变化，不能直接把同名结果视为同一道题。

评估引擎改善应固定 corpus 和 runner，再对比引擎前后版本；评估扩面应固定引擎，比较 corpus/枚举前后，并明确新增项。两项同时改变时，不用一条总通过数曲线混合归因。现有 +415 应保留为原提交口径的通过数变化。

## 6. 最小修复 diff：P0 范围

完整 unified diff 随本报告提供，并在附录内嵌；它只改 fetch-wasm-subset.sh 和 testharness.rs。

### 6.1 fetch 修改

- 移除四哨兵早退，暂时禁用快取。
- 用单一 WPT_PATHS 驱动 sparse 获取、归档导出和复制。
- 两种入口都检查 HEAD 等于固定 pin，按 Git 对象导出 stage。
- 必需资产缺席直接失败，alias 在 stage 内生成。
- 全部目标先预检；扫描目录出现额外/冲突文件则拒绝并保留，避免删除本地独有语料。
- 保留原来的五次 checkout 重试。

**行为代价**：未设置 WPT_SOURCE 时，每次显式导入会重新联网；FORCE 暂时没有额外作用。旧目录有多余探针/旧版本文件时，需将其保留到扫描根之外再导入。P0 没有整根原子发布，复制中途失败仍可能留下部分更新；不能单独用它证明直接 CLI 运行的语料完整。

P0 是便于先落地的保守方案。正式缓存不能以“增加几个哨兵”恢复，必须等完整锁校验上线。

### 6.2 runner 修改

保留现有函数返回类型和正常路径，只将：

- read_dir 错误；
- DirEntry 枚举错误；
- case 源读取错误；

转换成显式 load Fail。目录错误在页面执行前直接返回；case 错误保留源路径并继续收集诊断。保留现有 WASM_CASES fallback、filter、skip、环境和 query 行为，避免此次最小补丁意外改统计语义。

完整锁上线后，正式 corpus 模式不应静默降级至历史 WASM_CASES；如确需 legacy smoke，应有独立 suite/mode 身份。P0 保留 fallback 不表示认可其作为完整语料证明。

### 6.3 验证状态

| 检查 | 本次结果 | 不能由此推导 |
|---|---|---|
| 原脚本 7 项功能复现 | 7/7 断言符合预期 | 不是浏览器失败率 |
| importer 12 项回归记录 | 全部断言通过；包括 9 组前后对照与两条真实 Git 获取入口检查、目标父路径冲突 | 不是 12 个 WPT 用例 |
| 现有结果门禁 8 项合成检查 | 8/8 | 不是实际执行了 133 个 WPT |
| bash -n | 原脚本和草案均通过 | 只证明 shell 语法 |
| git apply --check | 两份补丁对精确快照均通过 | 没有应用到仓库；不证明编译 |
| Rust 编译/单元测试 | NOT_RUN，环境没有 Rust 工具链 | 不宣称 runner 补丁已编译 |
| 浏览器/真实完整 WPT/性能 | NOT_RUN | 不宣称兼容性或性能提升 |

全部执行的夹具均受 15 秒墙钟与 128 MiB 进程组 RSS 守卫保护，守卫未触发。日志中旧版复现约 0.438 秒、修复对照约 1.606 秒、结果门禁约 0.084 秒；这是微型夹具运行成本，不可外推真实语料导入或浏览器性能。

回归使用临时脚本副本，将 pin 替换为合成 Git 提交，将 origin 替换为 file:// 本地仓库。生产草案仍使用真实 pin 和官方 URL；两个入口实际执行 Git 操作并逐字节比较产物。旧版可选资产缺失复现另使用 acquisition stub，它只验证分支行为。

## 7. 离线回归矩阵与分阶段验收

### 7.1 当前已实现的离线验证

| 场景 | 原版 | P0 草案 |
|---|---|---|
| 完整本地源 | 成功但缺 11 个夹具目标 | 全目标存在，字节对应提交 |
| 远端入口改接本地 Git | 原在线资产导入成功 | 与本地入口产物字节一致 |
| 四哨兵齐全、其余缺失 | 错误快取成功 | 完整重新导入 |
| source 无版本/错误 HEAD | 接受 | 发布前拒绝 |
| source dirty/未跟踪用例 | cp 混入 | Git archive 不导入 |
| 目标额外源文件 | 保留且会被枚举 | 零目标写入拒绝，文件保留 |
| 固定提交缺必需 IDL | 本地遗漏不报；在线条件跳过 | 本地/远端入口均拒绝 |
| 非哨兵字节损坏 | 哨兵命中不修复 | 显式重新导入修复 |
| 目标父路径类型冲突 | 原行为不作为期望 | 发布前拒绝并保留 |

### 7.2 清单与 runner 上线时必须增加的测试

| 组 | 夹具与断言 | 验收阶段 |
|---|---|---|
| 资产精确集合 | 删除任一非哨兵、增加同数量不同页、截断 Wasm、替换 harness、别名字节不符 | lock verification 必须拒绝 |
| 合法资产 | 合法零字节、目录内辅助文件、资源内后缀像测试的 HTML | 不误判缺件，不误加入执行计划 |
| 版本与发布 | 错 revision、旧 lock、共享资源被换版、中断 stage、发布冲突 | 旧完整 generation 可继续读；失败 stage 不算已安装 |
| 运行期读取 | 真实用例读失败、子目录 read_dir 失败、可注入 DirEntry Err | 有结构化 infra 诊断，进程失败，计划键不静默消失 |
| 删除用例 | 在成功枚举前删预期源 | 由清单发现；不能只测 read 错误 |
| 平台权限 | 非 root 下权限故障；Windows 删除/锁定差异 | 不用 root chmod 假装模拟 EACCES，无法触发时标 NOT_RUN |
| 环境组合 | 缺省、window-only、dedicated-only、worker shorthand、shared/service-only、jsshell | 仅调度声明且支持的环境，所有排除有理由 |
| query | 两个 query、显式空串、HTML variant、source filter/环境精确 filter | query 原样保留，不自动多加基础键，结果严格等于计划 |
| 结果质量 | 缺案、重复、未知键、缺子测、truncated JSON、缺子测 status 字段 | 既有 binding gate 拒绝；Timeout/NotRun 标不完整 |
| harness 终态 | 缺显式完成信号、infra sidecar 缺失或不一致 | 新增契约校验拒绝，现有 check_results 没有此字段 |
| 真宿主 smoke | 一个独立无依赖案、IDL 案、window/worker 各一，固定二进制与语料 | 真正执行；再推进整套 133-key 范围对账 |

I/O 注入应只控制文件系统返回值，不替换被测枚举/读取实现；另有真实文件系统夹具，避免测试只证明 mock。Rust helper 可抽离为纯计划/发现函数，在不启动 V8 的单元测试中覆盖；真实页面 smoke 用于证明调度与 wrapper 接线，不能由 Python 模型替代。

### 7.3 建议实施顺序

1. **P0：止住错误成功和无声漏项。** 审阅并实施附件补丁；在具备 Rust 的宿主做局部编译/测试。
2. **P1：完整锁与纯校验器。** 扩展附带静态 inventory，补齐共享资产摘要和生成关系，完成 source/variant 独立计划。
3. **P2：原子独立语料根与 runner 入口预检。** 让缓存复用有证据，直接 CLI 也无法绕过完整性检查。
4. **P3：精确环境/query 调度和门禁接入。** 使用清单驱动枚举，保留历史 key 映射，将 coverage/infra 与行为成绩分开。
5. **P4：固定口径复验。** 首先验证新的导入和计划，再独立评估引擎共同子测集合的真实变化。

没有必要为了 P0 同时重构所有 corpus runner；但同类静默扫描模式可以作为后续独立任务，不能把本专项结果外推为全仓已整改。

## 8. 仓库交付、复核与交接

### 8.1 仓库内可直接读取的材料

| 材料 | 用途与边界 |
|---|---|
| 本文与附录 A | 源码事实、设计、验收矩阵及完整 P0 diff；P0–P4 均未实施 |
| [zeroweb-wasm-corpus-minimal-2026-12-20.diff](wasm-corpus-integrity-2026-12-20/zeroweb-wasm-corpus-minimal-2026-12-20.diff) | 与原始交付逐字节相同；两个目标文件的未应用修复草案 |
| [zeroweb-wasm-pinned-inventory-2026-12-20.json](wasm-corpus-integrity-2026-12-20/zeroweb-wasm-pinned-inventory-2026-12-20.json) | 155 个资产、98 个候选、67 个选中源及 133 个静态计划键；不是完整生产锁，也不是浏览器结果 |
| [Wasm 导入与枚举漏项的技术经验](../learnings/bugs/2026-12/2026-12-20-wasm-corpus-partial-import-silent-omission.md) | 根因与防再发约束；明确尚未修复 |

首次研究交付的 `zeroweb-wasm-corpus-evidence-2026-12-20.zip` 仍保留在用户已保存文件中，包含原脚本、临时草案、离线夹具、守卫、JSON 回执、许可证和复跑 README。该包属于 `7ca66e44` 基线的历史证据，本次不将压缩包或原始运行日志加入 Git。第 6–7 节完整记录其结果与边界；本仓库内的方案、最小 diff 和静态 inventory 足以供并行 agent 评审与继续实现，不要求它先取得外部证据包。

### 8.2 接手时先做轻量复核

从仓库根目录核对目标文件 blob；结果应与第 1.1 节相同，否则先审阅并行修改，再调整草案：

```sh
git hash-object tests/wpt-runner/scripts/fetch-wasm-subset.sh
git hash-object tests/wpt-runner/src/testharness.rs
git apply --check docs/research/wasm-corpus-integrity-2026-12-20/zeroweb-wasm-corpus-minimal-2026-12-20.diff
```

`git apply --check` 只检查可应用性，不会应用补丁，也不证明编译或行为正确。不要用附带 inventory 重新定义当前结果为期望，不能仅把 `complete_integrity_lock=false` 改成 `true` 后直接发布。应按第 4 节补完整锁，再以独立期望计划对实际结果做对账。

本轮文档提交只更新研究、两个文档入口和技术经验，并附上述两份参考文件；没有把草案应用到 `tests/`，也没有修改 CI 或历史 WPT 成绩。后续实施 agent 应在本报告末尾追加阶段、实际实现提交、运行环境与验收证据，保留原始研究锚，便于区分文档、实现与复验三种状态。

## 来源

- [S1 指定提交与原验证说明](https://github.com/leizongmin/ZeroWeb/commit/e7448967f17ae78d020a5985d88bc2be17c43ce2)
- [S2 固定 main 的 fetch-wasm-subset.sh](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/scripts/fetch-wasm-subset.sh)
- [S3 固定 main 的 testharness.rs](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/src/testharness.rs)
- [S4 CLI 完整性与退出路径](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/src/main.rs)
- [S5 worker wrapper 与环境选择](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/src/testharness_workers.rs)
- [S6 固定 WPT 的 idlharness.any.js](https://github.com/web-platform-tests/wpt/blob/c154e12b61df783fb65da501f1b414c4a35db3bb/wasm/jsapi/idlharness.any.js)
- [S7 固定 WPT 的 load_wasm.js](https://github.com/web-platform-tests/wpt/blob/c154e12b61df783fb65da501f1b414c4a35db3bb/wasm/resources/load_wasm.js)
- [S8 固定 WPT 的 idlharness.js](https://github.com/web-platform-tests/wpt/blob/c154e12b61df783fb65da501f1b414c4a35db3bb/resources/idlharness.js)
- [S9 固定 WPT 的服务器 URL rewrite](https://github.com/web-platform-tests/wpt/blob/c154e12b61df783fb65da501f1b414c4a35db3bb/tools/serve/serve.py)
- [S10 Makefile 的 Wasm 入口](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/Makefile)
- [S11 corpus 字节读取与解码](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/src/wpt_file_loader.rs)
- [S12 WPT 官方 testharness globals 与 variants 文档](https://web-platform-tests.org/writing-tests/testharness.html)
- [S13 固定 WPT 的 manifest 源文件与 URL helper](https://github.com/web-platform-tests/wpt/blob/c154e12b61df783fb65da501f1b414c4a35db3bb/tools/manifest/sourcefile.py)
- [S14 当前 wptfyi_gap 的 key 转换](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/scripts/wptfyi_gap.py)
- [S15 既有源码、产物与结果绑定门禁](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/docs/engineering/wpt-binding-gate.md)
- [S16 既有检查器 check_results](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/scripts/zeroweb_binding_gate.py)
- [S17 goals/lib.sh 与共享语料 pin](https://github.com/leizongmin/ZeroWeb/blob/7ca66e4434d554fd2e25b61bcb7b8798ca62bd62/tests/wpt-runner/scripts/goals/lib.sh)
- [S18 固定 WPT jsapi Git tree](https://api.github.com/repos/web-platform-tests/wpt/git/trees/e0cb7dfa1b14b754f9ba5a34c2cbf2c2c557d22e?recursive=1)

- [S19 文档入库前复核的 fetch 脚本](https://github.com/leizongmin/ZeroWeb/blob/d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c/tests/wpt-runner/scripts/fetch-wasm-subset.sh)
- [S20 文档入库前复核的 runner](https://github.com/leizongmin/ZeroWeb/blob/d0d4ba08f4d9ae1e8b688b8d4b21441937ac344c/tests/wpt-runner/src/testharness.rs)

## 附录 A：完整 P0 diff（未应用）

以下补丁基于第 1.1 节固定 main，正文已说明行为代价与验证边界。


~~~diff
--- a/tests/wpt-runner/scripts/fetch-wasm-subset.sh
+++ b/tests/wpt-runner/scripts/fetch-wasm-subset.sh
@@ -1,7 +1,7 @@
 #!/usr/bin/env bash
-# Fetch the full upstream WebAssembly wasm/jsapi corpus + IDL assets via
-# sparse blob:none clone (upgraded from the 32-file page-wasm M1 whitelist).
-# wpt-data is gitignored; fetched on demand.
+# Import the pinned wasm/jsapi corpus and its shared assets.
+# Both inputs export committed objects; WPT_SOURCE working-tree edits are ignored.
+# Until a full manifest is available, explicitly importing always revalidates.
 
 set -euo pipefail
 
@@ -9,81 +9,110 @@
 REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
 WPT_DATA="${REPO_ROOT}/tests/wpt-runner/wpt-data"
 WPT_REV="c154e12b61df783fb65da501f1b414c4a35db3bb"
-
-SENTINEL_JSAPI="${WPT_DATA}/wasm/jsapi/exception/basic.tentative.any.js"
-SENTINEL_IDL="${WPT_DATA}/wasm/jsapi/idlharness.any.js"
-SENTINEL_RES="${WPT_DATA}/wasm/resources/load_wasm.js"
-SENTINEL_PARSER="${WPT_DATA}/resources/WebIDLParser.js"
-if [[ -s "${SENTINEL_JSAPI}" && -s "${SENTINEL_IDL}" && -s "${SENTINEL_RES}" && -s "${SENTINEL_PARSER}" && "${FORCE:-0}" != "1" ]]; then
-  echo "WebAssembly wasm/jsapi full corpus already present (WPT ${WPT_REV}); FORCE=1 to refetch"
-  exit 0
-fi
-
-if [[ -n "${WPT_SOURCE:-}" ]]; then
-  mkdir -p "${WPT_DATA}/wasm" "${WPT_DATA}/resources" "${WPT_DATA}/interfaces"
-  cp -R "${WPT_SOURCE}/wasm/jsapi" "${WPT_DATA}/wasm/"
-  cp "${WPT_SOURCE}/resources/testharness.js" "${WPT_SOURCE}/resources/testharnessreport.js" \
-    "${WPT_DATA}/resources/"
-  echo "WebAssembly wasm/jsapi corpus ready from WPT_SOURCE"
-  exit 0
-fi
+WPT_PATHS=(
+  "wasm/jsapi"
+  "wasm/resources"
+  "wasm/incrementer.wasm"
+  "resources/testharness.js"
+  "resources/testharnessreport.js"
+  "resources/idlharness.js"
+  "resources/webidl2/lib/webidl2.js"
+  "interfaces/wasm-js-api.idl"
+  "interfaces/wasm-web-api.idl"
+  "interfaces/html.idl"
+  "interfaces/dom.idl"
+  "interfaces/webidl.idl"
+  "common/gc.js"
+)
 
 TMP="$(mktemp -d)"
 trap 'rm -rf "${TMP}"' EXIT
+if [[ -n "${WPT_SOURCE:-}" ]]; then
+  CHECKOUT="${WPT_SOURCE}"
+else
+  CHECKOUT="${TMP}/wpt"
+  git init -q "${CHECKOUT}"
+  git -C "${CHECKOUT}" remote add origin https://github.com/web-platform-tests/wpt.git
+  printf '/%s\n' "${WPT_PATHS[@]}" |
+    git -C "${CHECKOUT}" sparse-checkout set --no-cone --stdin
+  git -C "${CHECKOUT}" fetch --filter=blob:none --depth 1 --no-tags origin "${WPT_REV}" 2>&1 | tail -1
+  checkout_ok=0
+  for attempt in 1 2 3 4 5; do
+    if git -C "${CHECKOUT}" checkout --detach FETCH_HEAD 2>&1 | tail -1; then
+      checkout_ok=1
+      break
+    fi
+    echo "checkout attempt ${attempt} failed; retrying" >&2
+    sleep 5
+  done
+  if [[ "${checkout_ok}" != "1" ]]; then
+    echo "checkout failed after retries" >&2
+    exit 1
+  fi
+fi
 
-git init -q "${TMP}/wpt"
-git -C "${TMP}/wpt" remote add origin https://github.com/web-platform-tests/wpt.git
-git -C "${TMP}/wpt" sparse-checkout set --no-cone \
-  "wasm/jsapi/**" \
-  "wasm/resources/**" \
-  "wasm/incrementer.wasm" \
-  "resources/testharness.js" \
-  "resources/testharnessreport.js" \
-  "resources/idlharness.js" \
-  "resources/webidl2/lib/webidl2.js" \
-  "interfaces/wasm-js-api.idl" \
-  "interfaces/wasm-web-api.idl" \
-  "interfaces/html.idl" \
-  "interfaces/dom.idl" \
-  "interfaces/webidl.idl" \
-  "common/gc.js"
-git -C "${TMP}/wpt" fetch --filter=blob:none --depth 1 --no-tags origin "${WPT_REV}" 2>&1 | tail -1
-checkout_ok=0
-for attempt in 1 2 3 4 5; do
-  if git -C "${TMP}/wpt" checkout --detach FETCH_HEAD 2>&1 | tail -1; then
-    checkout_ok=1
-    break
-  fi
-  echo "checkout attempt ${attempt} failed; retrying" >&2
-  sleep 5
-done
-if [[ "${checkout_ok}" != "1" ]]; then
-  echo "checkout failed after retries" >&2
+revision="$(git -C "${CHECKOUT}" rev-parse --verify HEAD)"
+if [[ "${revision}" != "${WPT_REV}" ]]; then
+  echo "WPT source revision ${revision} does not match pinned ${WPT_REV}" >&2
   exit 1
 fi
 
-mkdir -p "${WPT_DATA}/wasm" "${WPT_DATA}/resources" "${WPT_DATA}/interfaces" "${WPT_DATA}/common"
-rm -rf "${WPT_DATA}/wasm/jsapi" "${WPT_DATA}/wasm/resources"
-cp -R "${TMP}/wpt/wasm/jsapi" "${WPT_DATA}/wasm/"
-if [[ -d "${TMP}/wpt/wasm/resources" ]]; then
-  cp -R "${TMP}/wpt/wasm/resources" "${WPT_DATA}/wasm/"
-fi
-if [[ -f "${TMP}/wpt/wasm/incrementer.wasm" ]]; then
-  cp "${TMP}/wpt/wasm/incrementer.wasm" "${WPT_DATA}/wasm/incrementer.wasm"
-fi
-cp "${TMP}/wpt/resources/testharness.js" "${TMP}/wpt/resources/testharnessreport.js" \
-  "${TMP}/wpt/resources/idlharness.js" "${WPT_DATA}/resources/"
-mkdir -p "${WPT_DATA}/resources/webidl2/lib"
-cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/webidl2/lib/webidl2.js"
-cp "${TMP}/wpt/resources/webidl2/lib/webidl2.js" "${WPT_DATA}/resources/WebIDLParser.js"
-for idl in wasm-js-api wasm-web-api html dom webidl; do
-  if [[ -f "${TMP}/wpt/interfaces/${idl}.idl" ]]; then
-    cp "${TMP}/wpt/interfaces/${idl}.idl" "${WPT_DATA}/interfaces/${idl}.idl"
+STAGE="${TMP}/stage"
+mkdir -p "${STAGE}"
+# Export Git objects, not the dirty/untracked files in a local working tree.
+git -C "${CHECKOUT}" archive "${WPT_REV}" -- "${WPT_PATHS[@]}" |
+  tar -xf - -C "${STAGE}"
+for relative in "${WPT_PATHS[@]}"; do
+  if [[ ! -d "${STAGE}/${relative}" && ! -s "${STAGE}/${relative}" ]]; then
+    echo "Missing required WPT asset: ${relative}" >&2
+    exit 1
   fi
 done
-if [[ -f "${TMP}/wpt/common/gc.js" ]]; then
-  cp "${TMP}/wpt/common/gc.js" "${WPT_DATA}/common/gc.js"
-fi
+# Upstream's generated parser URL is supplied by the pinned webidl2 bundle.
+cp "${STAGE}/resources/webidl2/lib/webidl2.js" "${STAGE}/resources/WebIDLParser.js"
+COPY_PATHS=("${WPT_PATHS[@]}" "resources/WebIDLParser.js")
 
-COUNT=$(find "${WPT_DATA}/wasm/jsapi" -name '*.any.js' -o -name '*.window.js' -o -name '*.html' | wc -l)
-echo "WebAssembly wasm/jsapi full corpus ready (${COUNT} test files, WPT ${WPT_REV})"
+# Preserve local-only files. A full manifest can later separate them explicitly.
+# Preflight every destination before overwriting any existing asset.
+for relative in "${COPY_PATHS[@]}"; do
+  target="${WPT_DATA}/${relative}"
+  parent="$(dirname "${target}")"
+  while [[ "${parent}" == "${WPT_DATA}" || "${parent}" == "${WPT_DATA}/"* ]]; do
+    if [[ -L "${parent}" ]] || { [[ -e "${parent}" ]] && [[ ! -d "${parent}" ]]; }; then
+      echo "WPT destination parent conflict for: ${relative}" >&2
+      exit 1
+    fi
+    parent="$(dirname "${parent}")"
+  done
+  if [[ -L "${target}" ]]; then
+    echo "Refusing symlink WPT destination: ${relative}" >&2
+    exit 1
+  fi
+  if [[ -d "${STAGE}/${relative}" && -e "${target}" ]]; then
+    if [[ ! -d "${target}" ]]; then
+      echo "WPT destination type conflict: ${relative}" >&2
+      exit 1
+    fi
+    find "${target}" -mindepth 1 -print0 > "${TMP}/existing-paths"
+    while IFS= read -r -d '' existing; do
+      extra="${existing#"${WPT_DATA}/"}"
+      source="${STAGE}/${extra}"
+      if [[ -L "${existing}" || ! -e "${source}" ]] ||
+        { [[ -d "${existing}" ]] && [[ ! -d "${source}" ]]; } ||
+        { [[ ! -d "${existing}" ]] && [[ -d "${source}" ]]; }; then
+        echo "Unmanaged or conflicting WPT path preserved: ${extra}" >&2
+        echo "Move it outside the wasm/jsapi and wasm/resources scan roots, then retry." >&2
+        exit 1
+      fi
+    done < "${TMP}/existing-paths"
+  elif [[ ! -d "${STAGE}/${relative}" && -d "${target}" ]]; then
+    echo "WPT destination type conflict: ${relative}" >&2
+    exit 1
+  fi
+done
+
+for relative in "${COPY_PATHS[@]}"; do
+  mkdir -p "$(dirname "${WPT_DATA}/${relative}")"
+  cp -R "${STAGE}/${relative}" "$(dirname "${WPT_DATA}/${relative}")/"
+done
+echo "WebAssembly wasm/jsapi corpus imported from committed WPT ${WPT_REV}"
--- a/tests/wpt-runner/src/testharness.rs
+++ b/tests/wpt-runner/src/testharness.rs
@@ -2739,15 +2739,43 @@
         }
     };
 
+    let load_failure = |path: String, action: &str, error: std::io::Error| {
+        (
+            path,
+            vec![HarnessSubtestResult {
+                name: action.into(),
+                status: HarnessStatus::Fail,
+                message: Some(error.to_string()),
+            }],
+        )
+    };
     let mut discovered: Vec<String> = Vec::new();
     let jsapi_dir = wpt_root.join("wasm/jsapi");
     if jsapi_dir.is_dir() {
         let mut stack = vec![jsapi_dir];
         while let Some(dir) = stack.pop() {
-            let Ok(entries) = std::fs::read_dir(&dir) else {
-                continue;
+            let directory_key = dir
+                .strip_prefix(wpt_root)
+                .unwrap_or(&dir)
+                .to_string_lossy()
+                .replace('\\', "/");
+            let entries = match std::fs::read_dir(&dir) {
+                Ok(entries) => entries,
+                Err(error) => {
+                    return vec![load_failure(directory_key, "read WebAssembly directory", error)];
+                }
             };
-            for entry in entries.flatten() {
+            for entry in entries {
+                let entry = match entry {
+                    Ok(entry) => entry,
+                    Err(error) => {
+                        return vec![load_failure(
+                            directory_key.clone(),
+                            "read WebAssembly directory entry",
+                            error,
+                        )];
+                    }
+                };
                 let path = entry.path();
                 if path.is_dir() {
                     stack.push(path);
@@ -2771,8 +2799,12 @@
         if filter.is_some_and(|f| !path.contains(f)) {
             continue;
         }
-        let Ok(case_source) = read_corpus_to_string(wpt_root.join(&path)) else {
-            continue;
+        let case_source = match read_corpus_to_string(wpt_root.join(&path)) {
+            Ok(source) => source,
+            Err(error) => {
+                cases.push(load_failure(path, "load WebAssembly case", error));
+                continue;
+            }
         };
         if wasm_jsapi_case_skipped(&path, &case_source) {
             continue;
~~~
