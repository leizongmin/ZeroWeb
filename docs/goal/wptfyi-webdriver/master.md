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
| H4 服务端缺口 | 进行中 | 已补：New Session capabilities（360/369，+323）；多窗口 new/switch/close（get_title 8/9、new_window/new.py 9/10、close_window/close.py 4/7）；参数校验（set_window_rect 67/72、set_timeouts 40/43→43/43、send_keys text 类型、status ready）；element_clear（clear.py 33→44→66/73、disabled.py 38/38）；脚本参数 webdriver 引用类型与元素引用解析；ExecuteScript/ExecuteAsyncScript Promise/top-level await、元素结果引用、Array-like 集合、script timeout；Element Click 指针序列/可交互与遮挡/OPTION 选择/链接导航（interactability 4→12/15、select 1→11/11、navigate 0→4/16、click 全片 33→57/122）；Element Send Keys 可交互/聚焦/contenteditable/file_upload 18/18；Get Active Element 2→6/8。CI 核验（run 52823055464）：`webdriver/tests` 355 → 776（+421）；run 52851853986：**776 → 944**（+168）；run 52875504519：**944 → 972（+28）**；run 52901621927：**972 → 991（+19，center_point 11/11）**。run 52948415107（head `3d73da51a`）入账 **991 → 1,049（+58）**；run 52978740870 因 reftest shard 4 90min 超时取消（六片 job timeout 已提至 130min / test-guard 7200s）；run 53007914374（head `2fc6920fc`）入账 **1,049 → 1,649（+600）**。新增 Actions 参数校验与 POST/DELETE `/actions` 路由：`perform_actions/invalid.py` 424/424、`perform.py` 26/27，`perform_actions/`+`release_actions/` 477 项通过；本地 full classic 255 文件 / 3,914 子测 **1,647 Pass**（此前 1,170，+477，零回归；CI 顺序下 1,649）。剩余大头：actions 事件执行、frame 切换、print、部分 window 状态/截图与少量 XPath 数据缺失；cookie、user_prompts/alert、shadow、webauthn、element-in-element 已落地；BiDi 未立项。2027-01-01 本地 full classic **3,041 / 3,914**；CI run 53114165366 入账 **webdriver/tests 1,782 → 3,113（+1,331）**，全量快照 **93.56%**；run 53133448239 入账 **webdriver/tests 3,113 → 3,122（+9）**，全量快照 **93.57%**（2,142,193/2,289,452）。2027-01-02 续补：Actions 实际事件执行与指针/触摸属性/边界事件、shadow selector 代理与嵌套 shadow root、行内子元素几何、窗口状态恢复/最小尺寸、元素截图、Print 校验/PDF；run 53153813408（head `2d839c6be`）运行中 |
| H5 BiDi | 未立项 | 449 文件 / 6,709 子测，需 WebSocket BiDi 服务端 |

## 当前卡点

- 首轮 CI 已跑（run 52785042781），快照待该 run aggregate 发布后核验 classic 入账数字。
- 已知限制：无本地 TLS（`url` fixture https→http 映射）；BiDi 不在首期；`classic/idlharness.window.html` 14 子测为 HTML testharness 形态未纳入。

## 验证

- 本地：`fetch-webdriver-subset.sh` → `cargo build --release --bin zero-webdriver --bin zero-renderer` →
  `ZW_WD_PYTHONPATH=/tmp/zw-wd-py zero-wpt-runner testharness-webdriver get_title/get.py --json`（7/9 Pass）
- `cargo clippy -p zero-wpt-runner -p zero-webdriver --all-targets -- -D warnings`
- `bash tests/wpt-runner/scripts/verify-wpt-aligned-reconciliation.sh`

## 2027-01-02 续补（iframe/历史与点击修复，待下一轮 coverage 核验）

已推送 `main`：iframe 上下文切换/嵌套帧/帧内交互与元素操作、Back/Forward 历史遍历与帧历史索引、ExecuteScript 节点与引用失效校验、链接点击 `_blank`/帧 `target` 导航、pagehide 历史页面快照恢复、页面重置时清理元素收养表、关闭帧点击与 computed label/role 返回 `no such window`、连续提示框队列，以及 JavaScript 链接 `window.open()` 打开新窗口。

本地定向实测：`back/back.py` 14/14、`forward/forward.py` 15/15、`element_click/navigate.py` 16/16、`element_click/click.py` 11/11、`execute_script/` 171/172（仅 `collections.py` options 集合身份 1 项失败）、`get_computed_label/get.py` 13/14、`get_computed_role/get.py` 11/12、`get_computed_label/iframe.py` 8/8、`get_computed_role/iframe.py` 6/6、`print/printcmd.py` 19/30。`element_click/` 全量 111/122，剩余集中在帧布局/滚动与 shadow 命中。coverage run `53173730311` 已完成并发布快照：全量 **93.57%**（2,142,337 / 2,289,453），`webdriver/tests` **3,123 → 3,615（+492）**，六片审计 complete/publishable=true。后续 run `53246810188`（head `14394b741`）已在最新 `main` 排队，包含上述全部提交。
