# wptfyi-webdriver 控制面

2026-12-30 · **Active**（立项）。归属 WPT 同版本对账专项；入口与设计见
[wptfyi-webdriver.md](../wptfyi-webdriver.md)，共享方案见
[docs/compat/wptfyi-aligned-reconciliation.md](../../compat/wptfyi-aligned-reconciliation.md)。

## 里程碑

| 阶段 | 状态 | 交付与证据 |
|---|---|---|
| H0 立项 + 语料 | 完成 | `fetch-webdriver-subset.sh` 拉 pin rev 的 `webdriver/**` + `tools/webdriver/**`（987 个 .py；本地实跑成功）；`make fetch-wpt-webdriver` |
| H1 harness MVP | 完成（本地实测） | `wptfyi_webdriver.py` + `wptfyi_webdriver_plugin.py`：启动 `zero-webdriver` + 本地 HTTP 资源服务（静态 + `inline.py`），覆盖 `url` fixture 走 HTTP，pytest 结果归并为 `[[case, subtests]]` JSON。`get_title/get.py` 9 项 **7 Pass**（2 项 `window/new` 缺端点）；collection 计数与 wpt.fyi 一致（9） |
| H2 CI 接入 | 完成（待首轮 CI 核验） | `zero-wpt-runner testharness-webdriver` 子命令；`ci-shards.yml` 独立 `webdriver` shard（`time_limit: 5400`）；`weekly.yml` 条件构建 `zero-webdriver`/`zero-renderer` + `pip install --target` pytest/pytest-asyncio/websockets。`zero-webdriver` 补 `Cache-Control: no-cache`（WPT `assert_response_headers` 硬断言） |
| H3 首轮核验 | 待跑 | 下一轮 weekly coverage 后看 `/webdriver/tests/classic` 覆盖与通过数（快照 714 文件 / 10,712 子测当前 UNKNOWN） |
| H4 服务端缺口 | 待办（WebDriver 服务端） | `POST /session/{id}/window/new`（`closed_window` fixture 116 文件）、alerts/user prompts、`execute_async_script` 回调、`POST /session/{id}/frame` 等按首轮 FAIL 簇补 |
| H5 BiDi | 未立项 | 449 文件 / 6,709 子测，需 WebSocket BiDi 服务端 |

## 当前卡点

- 首轮 CI 未跑：`webdriver` shard 尚未进入任何快照；`H2` 的 workflow 改动下次 `run_wptfyi_coverage` 验证。
- 已知限制：无本地 TLS（`url` fixture https→http 映射）；BiDi 不在首期。

## 验证

- 本地：`fetch-webdriver-subset.sh` → `cargo build --release --bin zero-webdriver --bin zero-renderer` →
  `ZW_WD_PYTHONPATH=/tmp/zw-wd-py zero-wpt-runner testharness-webdriver get_title/get.py --json`（7/9 Pass）
- `cargo clippy -p zero-wpt-runner -p zero-webdriver --all-targets -- -D warnings`
- `bash tests/wpt-runner/scripts/verify-wpt-aligned-reconciliation.sh`
