# wptfyi-webdriver — 独立 Python/WebDriver harness（立项 2026-12-30）

**状态**：MVP 已落地并本地实跑（classic `get_title/get.py` 7/9 通过）；待首轮 CI 核验。
**归属**：WPT 同版本对账专项（覆盖恢复/基础设施），共享方案见
[docs/compat/wptfyi-aligned-reconciliation.md](../compat/wptfyi-aligned-reconciliation.md)。

## 背景与目标

wpt.fyi 全量清单里 `/webdriver/tests/**` 共 **714 文件 / 10,712 子测**（run 52695979128
快照中 100% UNKNOWN，占 96% 缺口约 17%）。它们是 pytest 风格 Python 测试
（`def test_*` + `tests.support.fixtures` + WPT 自带 `tools/webdriver` 客户端），
与 testharness 通道互斥，无法由 JS runner 执行。

目标：用独立 Python harness 让这些子测进入同版本对账快照（`c=[pass,total]` 对齐
wpt.fyi：每个 pytest item 一个子测）。

## 构成

| 组件 | 路径 | 说明 |
|---|---|---|
| 语料 fetch | `tests/wpt-runner/scripts/fetch-webdriver-subset.sh` | sparse blob:none clone pin rev `378208ebc4…` 的 `webdriver/**` + `tools/webdriver/**` → `wpt-data/webdriver/`、`wpt-data/tools/webdriver/webdriver/`（`make fetch-wpt-webdriver`） |
| harness | `tests/wpt-runner/scripts/wptfyi_webdriver.py` | 启动 `zero-webdriver` + 本地 HTTP 资源服务（静态 + `inline.py` handler），写 `WDSPEC_CONFIG_FILE`，跑 pytest 并归并 JSON |
| pytest 插件 | `tests/wpt-runner/scripts/wptfyi_webdriver_plugin.py` | 覆盖 WPT `url` fixture 走 HTTP（`tests.support.fixtures.url` 临时替换）；`pytest_runtest_makereport` 逐项记录 |
| runner 入口 | `zero-wpt-runner testharness-webdriver [filter] --json` | `main.rs` 转调 Python harness，stdout 即 `--json` 同形输出（CI 矩阵与其余 suite 一致） |
| CI | `ci-shards.yml` `webdriver` shard + `weekly.yml` | 条件构建 `zero-webdriver` + `zero-renderer`，`pip install --target` pytest/pytest-asyncio/websockets，`time_limit: 5400` |
| 被测服务 | `apps/webdriver` | ZeroWeb classic WebDriver 服务端（36 endpoint，session 隔离 renderer 子进程） |

## 子测映射

pytest nodeid `tests/classic/get_title/get.py::test_payload` →
case `/webdriver/tests/classic/get_title/get.py`，subtest `test_payload`。
wpt.fyi 该文件 `[9,9]` 与本机 `pytest --collect-only` 9 items 一致。

## 首期范围与限制

- **classic WebDriver 语料**（`--suite classic`，清单 3,928 子测 / 256 文件）：
  `run_encoding_cases` 同形，已在 `get_title/get.py` 实测 7/9 通过（2 项因
  `POST /session/{id}/window/new` 未实现）。
- **BiDi 语料**（449 文件 / 6,709 子测）暂不纳入：需 WebSocket BiDi 服务端，
  另行立项。
- **HTTPS**：ZeroWeb 网络栈无本地自签证书信任通道，`url` fixture 的 https 映射到
  本机 HTTP 端口（plugin 层环境覆盖，不改断言）；显式依赖 https 安全上下文的
  少量用例会如实失败。
- **已知服务端缺口**（首轮分类用，非 harness 缺陷）：`window/new`（`closed_window`
  fixture 涉及 116 个 classic 文件）、alerts/user prompts、`execute_async_script`
  回调、`/session/{id}/frame` 等，按真实 Fail 记账，后续由 WebDriver 服务端补齐。

## 验证（本地）

```bash
make fetch-wpt-webdriver
cargo build --release --bin zero-webdriver --bin zero-renderer
python3 -m pip install --target /tmp/zw-wd-py pytest pytest-asyncio websockets
ZW_WD_PYTHONPATH=/tmp/zw-wd-py \
  ./target/test-guard --per-proc-mem 6 --total-mem 10 --time-limit 240 -- \
  ./target/release/zero-wpt-runner testharness-webdriver get_title/get.py --json
# → [["/webdriver/tests/classic/get_title/get.py", [...9 subtests, 7 Pass...]]]
```
