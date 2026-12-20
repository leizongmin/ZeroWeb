# WPT 源码、产物与结果绑定门禁

`scripts/zeroweb_binding_gate.py` 把一次 WPT testharness 运行绑定到明确的源码、数据集、构建产物和测试计划。冻结源码之后补入修改、换用旧 runner、漏跑子测、批次中途退出，或暂存区只收录部分 hunk，都会使对应校验失败。

起因是 [2026-12-11 的 k349 冻结 bin 事故](../learnings/bugs/2026-12/2026-12-11-frozen-bin-partial-hunk-drift-extraction.md)：首次二进制构建后，part06 又增加第三处修改；重建后有两个 importNode 子测从 Fail 变成 Pass。只有二进制 MD5 和通过数，无法说明结果覆盖了最终提交的源码。该问题的[修复提交](https://github.com/leizongmin/ZeroWeb/commit/b97a5d2a541115bcb3b0d536760c9138feb62363)与记录共同说明：需要同时约束输入、执行和提交候选。

## 门禁含义

| 校验对象 | 记录和拒绝条件 |
|---|---|
| 源码 | 所有 Git 跟踪文件的实际字节、路径、可执行位和符号链接；拒绝未声明的新文件、外部链接、冻结期间漂移；`source_id` 包含未提交改动 |
| WPT 数据 | 独立复制整个指定 corpus，按实际文件计算 `corpus_id`，包含 `testharness.js` 和依赖资源 |
| 构建 | 新建独占 target，从冻结目录构建；记录命令、环境摘要、工具链和外部材料；Cargo JSON 必须指向唯一的非测试 runner 产物并报告构建成功 |
| 执行 | 每腿有独立 runner 副本和计划；记录真实子进程退出状态、结果文件摘要、case 集和 `(case, subtest)` 集；拒绝信号退出、缺件、重复项、截断 JSON 和退出码矛盾 |
| 提交候选 | `--candidate` 比较工作树；`--candidate-index` 比较 Git stage 0 blob，能发现工作树完整但部分 hunk 未暂存 |

`BOUND` 表示证据对应这些输入。`all_pass` 才描述子测是否全绿；`acceptance` 始终为 `NOT_ASSESSED`。正常退出 1 且完整的 Fail 结果可以是有效的 `BOUND` 证据。`Timeout`、`NotRun` 会标记 `complete: false`，严格验收拒绝这种结果。既有行为基线、性能门禁和产品验收继续独立执行，不能用 `BOUND` 代替它们。

## 前置条件与 Make 入口

当前支持 POSIX、Python 3.10+、Git；真实构建还需要 Rust/Cargo、已准备的 WPT 数据和匹配平台的 V8 archive。所有构建与 runner 子进程都必须带内存和墙钟守卫。

构建、运行和工具回归的 Make 入口只使用**已编译的** `target/test-guard`，不会自动裸编译守卫；verify 只做文件校验。Linux 首次准备可在已有 systemd 用户会话中执行：

```bash
systemd-run --user --scope -p MemoryMax=2G -p MemorySwapMax=0 \
  timeout --kill-after=5s 120s make target/test-guard
```

macOS 或没有 systemd 的环境，应使用该环境已审查的外层资源守卫完成自举。守卫配置见 [OOM 防护](../rally/oom-guard.md)。V8 和 WPT 数据也应在冻结前按现有入口准备，不能在冻结后继续改这些输入。

| 入口 | 必要参数 | 作用 |
|---|---|---|
| `make wpt-binding-test` | 已编译的守卫 | 运行绑定工具的 Python 回归；不构建 ZeroWeb |
| `make wpt-binding-build` | `BUNDLE`；可设 `RUSTY_V8_ARCHIVE` | 从既有 bundle 构建并冻结 `zero-wpt-runner` |
| `make wpt-binding-batch` | `BUNDLE`、`BATCH_DIR`、`SPEC` | 按独立计划串行运行整批 testharness 腿 |
| `make wpt-binding-verify` | 同上；当前目录为待提交仓库根 | 复核外部计划、整批证据、完整覆盖、工作树和 index |

入口按 `build` → `batch` → `verify` 顺序调用，不要对这三个阶段使用 `make -j`。Make 默认构建预算为单进程 8 GiB、进程树 16 GiB、1800 秒；每腿运行预算为 4 GiB、8 GiB、900 秒，计划中的 `timeout` 可设更短的外层期限。需要其他预算或 feature 组合时，使用下面相同的 CLI 显式传入守卫与构建命令，不绕过守卫。

`BINDING_TEST_GUARD_JSON` 可为回归 fixture 指定另一套已审查的守卫完整 argv；Make 会传给嵌套测试。它不会替换 Make 自身的外层 `target/test-guard`。没有 Rust 的工具验证环境可在其已有外层守卫下直接调用 Python 测试，并设置该变量。

## 从完整候选冻结

先审阅并暂存任务的完整改动，再由协调者确定源码和 corpus。对 k349 一类多席修改，应在这里核对所有修改位置均已到位。若最初批准的候选本来就缺 hunk，哈希无法替代这次审阅。

`inspect` 生成独立输入锚；把文件交给执行席后，执行席只能使用里面的值，不能在发现不符时用自己的树重新生成“预期”。批次计划中的 case 和子测集合同样必须来自已批准的参考清单或固定上游注册源码，不能从待验结果反推。

以下示例从仓库根执行；源码、index 与 corpus 在整套操作期间保持不变。新脚本和 fixture 在冻结前也应纳入暂存区，否则未跟踪文件检查会拒绝它们。

```bash
export BINDING_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/zeroweb-binding.XXXXXX")"
export BUNDLE="$BINDING_ROOT/bundle"
export BATCH_DIR="$BINDING_ROOT/batch"
export SPEC="$BINDING_ROOT/spec.json"
export WPT_CORPUS="$PWD/tests/wpt-runner/wpt-data"

# 由协调者在完整候选与数据集已审阅后执行。
python3 scripts/zeroweb_binding_gate.py inspect . --corpus "$WPT_CORPUS" \
  > "$BINDING_ROOT/input-pins.json"

# 执行席使用已批准的 pins；不在不匹配时改写 pins。
SOURCE_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["source_id"])' "$BINDING_ROOT/input-pins.json")"
CORPUS_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["corpus_id"])' "$BINDING_ROOT/input-pins.json")"
python3 scripts/zeroweb_binding_gate.py freeze . "$BUNDLE" \
  --corpus "$WPT_CORPUS" --expected-source "$SOURCE_ID" --expected-corpus "$CORPUS_ID"
```

bundle 必须位于源码和 corpus 之外，且此前不存在。源码使用独立副本而不是链接到开发树；一次 bundle 只有一次构建机会，失败重试应使用新目录，避免从失败构建捡到旧文件。未跟踪或 ignored 文件若确实属于源码输入，应在 `inspect` 和 `freeze` 两次操作中用相同的 `--add <相对路径>` 声明；提交验收要求它最终出现在 index 中。外部 V8 archive 则走下面的材料声明。

### k349 精确计划

仓库保留了 [k349 参考计划](../../tests/wpt-runner/binding-plans/k349/plan-source.json)，其上游 revision 是 `92cf24df3e2ae47139c3c9b94fc05fb6ba369225`。136 个完整子测名来自固定上游源码的静态注册展开，与任何 ZeroWeb 本轮结果无关。公开事故记录只说明两个 importNode 子测改善，没有指定是哪两个，因此计划核对该页全部子测。

下面先核对目标 HTML 的字节，再从已审阅 fixture 生成批次计划。当前 runner 的过滤器是位置参数，不能写成 `--filter`。

```bash
python3 - <<'PY'
import hashlib
import json
import os
from pathlib import Path

reference = Path("tests/wpt-runner/binding-plans/k349")
provenance = json.loads((reference / "plan-source.json").read_text())
page = Path(os.environ["WPT_CORPUS"]) / provenance["case"]
if hashlib.sha256(page.read_bytes()).hexdigest() != provenance["source_sha256"]:
    raise SystemExit("Target page differs from the approved upstream reference")
spec = {"legs": [{
    "name": "dom-k349",
    "args": [provenance["suite"], provenance["filter"]],
    "expected_cases": json.loads((reference / "expected-cases.json").read_text()),
    "expected_keys": json.loads((reference / "expected-keys.json").read_text()),
    "timeout": 120,
}]}
Path(os.environ["SPEC"]).write_text(json.dumps(spec, indent=2) + "\n")
PY

make wpt-binding-build
make wpt-binding-batch
make wpt-binding-verify
```

`SPEC` 应与 `input-pins.json` 一同审阅、交付和保留。此页哈希只证明目标页对应固定参考；其他依赖资源由 `corpus_id` 绑定。要证明整个数据集来自某个纯净上游 revision，还需独立核对数据获取记录，不能把“记录了实际字节”解释成“证明了上游纯净性”。

### 构建材料与版本信息

`.cargo/config.toml` 的默认 V8 archive 位于 ignored 的 `.cargo/rusty_v8/archive`，不会随全部 tracked 源码导出。`wpt-binding-build` 使用 `RUSTY_V8_ARCHIVE` 指定的已有文件，未设置时取上述默认位置；缺文件直接失败。它通过 `--material-env RUSTY_V8_ARCHIVE=<文件>` 把 archive 复制到 bundle，记录摘要，并让 Cargo 使用这个副本。

冻结源码没有 `.git`。Make 从 `source.json` 读取原始 HEAD，显式传入 `ZERO_BUILD_COMMIT`；版本日期默认取该提交时间，也可由协调者提供 `SOURCE_DATE_EPOCH`。这些值用于 [产品版本元数据](../../build-support/product_version.rs)，包含脏改动的真正身份仍是 `source_id`。若使用 `ZERO_BUILD_VERSION`，也应在计划中固定其值。

等价的实际构建命令如下；`<epoch>` 应是协调者固定的非负 Unix 时间戳，`<head>` 来自 `source.json`：

```bash
python3 scripts/zeroweb_binding_gate.py build "$BUNDLE" \
  --cargo-bin zero-wpt-runner \
  --material-env "RUSTY_V8_ARCHIVE=$RUSTY_V8_ARCHIVE" \
  --env "ZERO_BUILD_COMMIT=<head>" --env "SOURCE_DATE_EPOCH=<epoch>" \
  --guard-json '["./target/test-guard","--per-proc-mem","8","--total-mem","16","--time-limit","1800","--"]' \
  --timeout 1860 \
  -- cargo build --locked --release --bin zero-wpt-runner --message-format=json-render-diagnostics
```

构建器强制使用 bundle 内新的 `CARGO_TARGET_DIR`，关闭 incremental；Cargo 的实际 executable 路径来自 `compiler-artifact` 消息，而不是猜测 `target/release`。`--artifact` 仅供受审查的自定义构建器或测试 fixture 使用，生产 Cargo 构建使用 `--cargo-bin`。

## 批次封印与开销

批次 spec 的 `legs` 是有序数组，每腿必须给出唯一 `name`、runner `args` 和独立的 `expected_cases`；严格提交验收还要求 `expected_keys`。可选 `env` 是 `NAME=VALUE` 字符串数组，可选 `timeout` 是正数。数据路径和 JSON 输出由门禁统一附加，不能在 `args` 中另设 `--wpt-data`、`--json` 或输出格式。

`run-batch` 在开始和整批结束时复核源码、corpus、构建材料。每腿继续校验自身可执行副本、守卫、真实退出状态、结果和计划。源码与 corpus 的全量扫描次数不随腿数线性增长；每腿仍复制并哈希 runner，没有以缓存 mtime 代替字节检查，也没有取消执行边界检查。

所有腿均生成有效结果且最后一次输入检查通过后，才写各腿 `run.json` 与最后的 `batch.json`。进程异常退出、覆盖检查失败、数据漂移或发布中断留下的目录不具备完整批次证据；不能按已有日志中的完成标记跳过部分腿，重试用新 `BATCH_DIR`。单独 `verify` 批次中的某一腿也会复核整个批次，不能绕过缺失的批次封印。

`verify-batch --spec` 重新比对协调者提供的外部计划；Make 再要求完整执行、精确子测覆盖和候选 index 相等。验证之后若重新暂存、格式化、rebase 或修改源码，必须针对新的候选重新验证；源字节变化则必须重新冻结、构建和运行。

## 并行 rally 接入

沿用 [Rally 运行规则](../rally/run-rules.md) 的独立 clone 分工。每流各有完整候选、`input-pins.json`、spec、bundle 和批次目录，构建 target 由 bundle 自带，不能指向共享开发 target。协调者先完成本流全部修改的收敛，再允许冻结；后续补刀生成新的输入锚和 bundle。

同一 bundle 的多腿优先用一个批次串行执行，避免多进程负载改变墙钟截断情况。需要不同 feature、工具链或编译参数时，各建独立 bundle。多 clone 可并行构建，但调度方必须把各流内存预算相加，给宿主保留余量；单任务的进程树守卫不是跨任务资源调度器。

合并或 rebase 后的 main 是组合候选，不能复用任一分流的 source 身份给它签收。组合源码变动后重新冻结、构建并执行相关批次；在记录 pass 增量、汇入趋势报告或提交前，先运行严格 verify。保存 `source.json`、`build.json`、外部 pins/spec 和整个批次目录，让结论可回查。现有 rally 配置、CSS 分腿脚本和 CI 聚合器不会自动读取这些 receipt，接入方必须把 verify 作为发布结果前的显式步骤。

## 验证范围

回归入口是 `make wpt-binding-test`。测试使用真实 Git 工作树、index、子进程和文件哈希，但构建的是小型可执行 fixture；覆盖冻结后补 hunk、未暂存 hunk、换包、材料或 corpus 漂移、空/截断/重复结果、缺子测、信号退出、Cargo 产物识别、并发目录冲突和批次部分完成等路径。它证明绑定工具的行为，不代表真实 ZeroWeb 构建或 WPT 兼容性通过。

当前适配的是 testharness 的 JSON 输出，不覆盖 reftest 图像、性能测量或所有宿主输入。Cargo/toolchain、系统库、字体、环境变量及构建配方仍需要可信的受控环境；receipt 是可复核的哈希记录，不是防恶意篡改签名，也不承诺跨机器构建出完全相同的二进制。常规使用中，守卫、脚本和参考计划都应来自已审阅的同一版本。
