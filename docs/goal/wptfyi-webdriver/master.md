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
| H3 首轮核验 | 完成（run 52785042781） | `webdriver` shard 成功 28 分钟：255 classic 文件 / 3,914 子测（与 wpt.fyi 逐文件计数 0 差异），**355 Pass / 3,559 Fail**；失败为服务端能力边界（`window/new` 354、user_prompts/async 723、cookie 下游 978、actions 204、frame 203、shadow 165、webauthn 95 等） |
| H4 服务端缺口 | 进行中 | 已补：New Session capabilities（360/369，+323）；多窗口 new/switch/close（get_title 8/9、new_window/new.py 9/10、close_window/close.py 4/7）；参数校验（set_window_rect 67/72、set_timeouts 40/43、send_keys text 类型）；element_clear 可编辑性 + InvalidElementState（clear.py 33/73、disabled.py 38/38）。另补脚本参数 webdriver 引用类型校验（arguments.py 各 9→29，+40）。CI 核验（run 52823055464）：`webdriver/tests` 355 → 776（+421）；run 52851853986：`webdriver/tests` **776 → 944**（+168，与本地一致）；run 52875504519：脚本参数元素引用解析（`AutomationValue::Element`）入账 **944 → 972（+28）**，六片审计 complete/publishable；点击中心点坐标（`DomEventDetail.client_x/y`，center_point 0→11/11）在 run 52901621927 入账 **972 → 991（+19）**。剩余：cookie、user_prompts/alert（含 async）、actions、frame、shadow、webauthn、element-in-element；脚本元素参数解析；focus/change/blur 事件 |
| H5 BiDi | 未立项 | 449 文件 / 6,709 子测，需 WebSocket BiDi 服务端 |

## 当前卡点

- 首轮 CI 已跑（run 52785042781），快照待该 run aggregate 发布后核验 classic 入账数字。
- 已知限制：无本地 TLS（`url` fixture https→http 映射）；BiDi 不在首期；`classic/idlharness.window.html` 14 子测为 HTML testharness 形态未纳入。

## 验证

- 本地：`fetch-webdriver-subset.sh` → `cargo build --release --bin zero-webdriver --bin zero-renderer` →
  `ZW_WD_PYTHONPATH=/tmp/zw-wd-py zero-wpt-runner testharness-webdriver get_title/get.py --json`（7/9 Pass）
- `cargo clippy -p zero-wpt-runner -p zero-webdriver --all-targets -- -D warnings`
- `bash tests/wpt-runner/scripts/verify-wpt-aligned-reconciliation.sh`
