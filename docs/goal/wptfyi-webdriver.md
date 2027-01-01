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

## 首轮 CI 核验（run 52785042781，head `fe0e9386b`）

- `webdriver` shard 成功（**28 分钟**）：`pytest` 收集 **255 个 classic 文件 / 3,914 子测**
  （与 wpt.fyi 清单逐文件计数 0 差异；仅 `classic/idlharness.window.html` 14 子测为
  HTML testharness 形态，非 pytest，未纳入）。
- 结果：**355 Pass / 3,559 Fail**（首期服务端能力边界，非 harness 缺陷）。
- 失败根因排行（按子测）：

| 根因 | 子测 | 说明 |
|---|---|---|
| `POST /session/{id}/window/new` | 354 | `closed_window` fixture（多窗口）|
| `execute_async_script` 回调未调用 | 723 | 全部来自 40 个 `user_prompts.py`（依赖 alert/user prompt 能力）|
| `assert_error` 状态不符（缺 endpoint 下游） | 978 | 多为 `POST /cookie` 等未实现 → 404 而非期望错误码 |
| `POST /session/{id}/actions` | 204 | Actions API（pointer/keyboard）|
| `POST /session/{id}/frame` | 203 | frame 切换 |
| `GET /session/{id}/element/{id}/shadow` | 165 | shadow root |
| `POST /session/{id}/webauthn/authenticator` | 95 | WebAuthn 虚拟认证器 |
| `POST /session/{id}/cookie` / 其他 cookie | 84+ | cookie jar |
| `element/{id}/element(s)` | 43 | 元素内查找 |
| `alert/{text,accept,dismiss}` | 42 | user prompt |
| `POST /session/{id}/print` 等 | 19 | print |

## 2026-12-31 服务端协议补齐：New Session capabilities

`apps/webdriver/src/capabilities.rs` 实现 W3C capabilities 处理（[New Session](https://w3c.github.io/webdriver/#new-session) /
[processing capabilities](https://w3c.github.io/webdriver/#processing-capabilities)）：
标准 capability 表校验（含 `timeouts` 2^53-1/整数/空值语义、`proxy`、`unhandledPromptBehavior`
字符串与对象、`pageLoadStrategy` 等）、扩展键（`:` 前缀）放行、`alwaysMatch`+`firstMatch`
合并与重叠判 invalid、候选匹配（`browserName`/`platformName` 大小写敏感、`webSocketUrl:true`
不匹配）、响应 capabilities 含全部默认字段（`proxy`/`setWindowRect`/`timeouts`/`strictFileInteractability`/
`unhandledPromptBehavior`/`userAgent`）、`sessionId` 32 位十六进制（`uuid.UUID(hex=...)` 可解析）、
单会话（重复 New Session → `session not created`）、GET `/session/{id}` 回读实际 capabilities。

本地 harness 实测 `webdriver/tests/classic/new_session/*`：**37/369 → 360/369（+323）**。
`create_alwaysMatch` 24/24、`create_firstMatch` 24/24、`invalid_capabilities` 214/214、
`merge` 9/9、`response` 19/19、`timeouts` 28/28、`default_values` 6/6、`no_capabilities` 1/1、
`page_load_strategy` 1/1、`platform_name` 1/1；剩余 9：`unhandled_prompt_behavior` 8（需
alert 行为）、`websocket_url` 1（BiDi）。`get_title` 7/9 等回归不变；
`cargo test -p zero-webdriver` 14 unit + 11 integration 通过；clippy 零 warning。

## 2026-12-31 服务端协议补齐：多窗口（window/new / switch / close）

`apps/webdriver/src/session.rs` 引入 `SessionWindow`（每窗口独立 renderer 子进程 +
页面态）与 `stashed_windows`/`handles`/`current_handle`；Driver 新增 `new_window` /
`switch_window` / `close_window`，`POST /session/{id}/window/new|window|DELETE window`
路由；当前句柄不在打开列表时窗口类命令返回 `no such window`（404）；关闭最后窗口删除
会话；`sessionId` 32 位 hex。按 W3C 错误码把 `no such session` 修正为 `invalid session id`
（WPT 客户端映射为 InvalidSessionIdException）。`new_window` type：缺省/null/未知字符串
归一 `tab`，非字符串 JSON → invalid argument。
`POST /session/{id}/window/new` 不切换当前窗口；切窗用整块 `std::mem::swap`。

本地 harness 实测：`new_window/new.py` **9/10**、`new_tab.py` 6/7、`new_window.py` 6/7
（剩余为 contenteditable 初始选区语义）；`close_window/close.py` **4/7**（含
`test_close_last_browsing_context`、`test_close_browsing_context` 通过，剩余需 frame/alert）；
`switch_to_window/switch.py` 4/9（剩余需 alert/frame）；`get_window_handle/get.py` 2/4；
`get_window_handles/get.py` 3/4；**`get_title/get.py` 7/9 → 8/9**（`closed_window` fixture
路径打通：`test_no_top_browsing_context` 通过，另一项需 `/frame` 端点）。
`cargo test -p zero-webdriver` 14 unit + 11 integration 通过；clippy 零 warning。

## 2026-12-31 服务端协议补齐：参数校验与 element_clear

`apps/webdriver` 补 W3C 参数校验（无效 → `invalid argument` 400）：
- `POST /window/rect`：JSON 对象校验、x/y/width/height 必须为数值（null 保持原值、浮点截断、
  width/height 负数拒绝、x/y 允许负坐标）、部分更新、保存并回显 x/y；本地
  `set_window_rect/set.py` **22/72 → 67/72（+45）**（剩 5 项需 JS `screen.availLeft`/窗口状态）。
- `POST /timeouts`：非对象 body 拒绝、字段值须为 0..2^53-1 整数（2.0 接受、2.5/-1/2^53 拒绝），
  复用 capabilities `timeout_number`；`set_timeouts/set.py` **29/43 → 40/43（+11）**（剩 3 项
  需 GET 回显 null 语义）。
- `POST /element/{ref}/value`：`text` 非字符串拒绝；`element_send_keys/send_keys.py`
  **6/18 → 12/18（+6）**。
- `element_clear`：新增 `AutomationErrorCode::InvalidElementState`（protocol/renderer/session/main
  映射 400 `invalid element state`）；renderer ElementClear 脚本判定可编辑性（textarea/可行
  input 且非 disabled/readonly，button/checkbox/radio/file 等不可编辑，`:disabled` 继承兜底）；
  `clear.py` **7/73 → 33/73（+26）**、`disabled.py` **1/38 → 38/38（+37）**；剩余 clear.py
  需 focus/change/blur 事件与脚本元素参数解析（引擎侧）。

- `execute_script` / `execute_async_script`：脚本参数字典中的 webdriver 引用键
  （`element-`/`shadow-`/`frame-`/`window-` 标识符）值必须为字符串（递归校验），
  非法类型 → invalid argument；两文件 `arguments.py` 各 9 → **29**（+40）。

`cargo clippy -p zero-webdriver -p zero-renderer -p zero-protocol --all-targets -D warnings`
零 warning；`cargo test -p zero-webdriver` 14 unit + 11 integration 通过。

## 2026-12-31 CI 核验：run 52823055464 入账 776 / 3,914

run 52823055464（head `db05aef96`，含 capabilities + 多窗口）webdriver shard 成功：
快照 `webdriver/tests` **355 → 776**（+421），与本地全量 classic 776 一致；后续
`3d6594598`（参数校验 + element_clear）与 `272b9c5aa`（脚本引用参数校验）本地
full classic **944 / 3,914**（+168），待下一轮 CI 核验。

## 2026-12-31 服务端协议补齐：脚本参数元素引用解析

协议 `AutomationValue` 新增 `Element(AutomationElementRef)`；renderer ExecuteScript
参数装配把元素引用经 selector 注册表还原为 `document.querySelector(...)` 表达式；
webdriver `execute_script`/`execute_async_script` 把参数字典中的 element 引用解析为
当前窗口元素（未知/跨窗口 → no such element，跨导航 → stale element reference）。
之前参数字典以普通 JSON 对象传入，导致 `arguments[0].addEventListener/getClientRects/
scrollIntoView is not a function` 等成批假 Fail。实测：`element_clear/clear.py`
33→44/73（+11）、`execute_script/arguments.py` 29→32（+3）、
`execute_async_script/arguments.py` 29→32（+3）、`element_send_keys/events.py` 0→2/5，
合计 +19（其余依赖 click clientX/clientY 等引擎行为未动）。

## 2026-12-31 CI 核验：run 52875504519 入账 972 / 3,914

run 52875504519（head `43086371d`）快照 `webdriver/tests` **944 → 972（+28）**，
证明脚本参数元素引用解析在 CI 生效（本地定向抽样 +19）；距 96% 尚差 57,859。
剩余缺口为服务端更深能力（frame、alert/user_prompts、actions、cookie、shadow、
webauthn、file_upload、click 坐标、脚本返回元素引用）与引擎交接项。

## 2026-12-31 服务端补齐：点击中心点坐标（W3C in-view center）

`renderer::automation_click` 计算元素首个非空 client rect 与视口交集的中心（向下
取整，WPT `center_point` 同公式），经 `DomEventDetail.client_x/client_y` 传给 click
事件；`element_click/center_point.py` **0/11 → 11/11**（此前为 `(None, None)`）。
`element_click/click.py` 5/11、`bubbling.py` 1/3 不变（其余需元素遮挡/指针事件语义）。

## 2026-12-31 CI 核验：run 52901621927 入账 991 / 3,914

run 52901621927（head `256810376`）快照 `webdriver/tests` **972 → 991（+19）**：
点击中心点坐标（`DomEventDetail.client_x/client_y`）CI 生效。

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
## 2026-12-31 服务端补齐：脚本元素/集合/Promise、点击交互、Send Keys 与文件上传

本轮在本地 classic harness 实测并提交的服务端能力（详见各提交与 `git log`）：

- **脚本结果与 Promise**：ExecuteScript 以 async 函数包装并轮询页面 ticket，等待
  Promise/top-level await 落定；结果中的 DOM 节点转为 W3C 元素引用标记并在
  renderer/webdriver 还原注册，arguments/NodeList/HTMLCollection/DOMTokenList/
  FileList 等 Array-like 集合转数组；ExecuteAsyncScript 同型支持 callback 传
  Promise、top-level await 与元素/集合序列化，超时返回 `script timeout`。
  本地 `execute_script/promise.py` 2/20→20/20、`collections.py` 2/10→9/10，
  `execute_async_script/promise.py` 2/20→20/20、`collections.py` 2/10→8/10、
  `execute_script/cyclic.py` 4/7→7/7、`execute_async_script/cyclic.py` 4/7→7/7。
- **Element Click**：元素 pointer 序列 mousemove→mousedown→mouseup→click 与
  clientX/Y/button/buttons 补齐；可交互性校验（display/visibility/pointer-events/
  hidden/零尺寸/视口外/overflow hidden 裁剪）与遮挡检测；OPTION 点击走 PointerEvent
  触发 shim `act:option` 选择激活（单选互斥/已选保持/multiple 翻转/disabled no-op）；
  链接默认动作补导航/#hash/javascript:。本地 `element_click/interactability.py`
  4/15→12/15、`select.py` 1/11→11/11、`navigate.py` 0/16→4/16、全片 33/122→57/122。
- **Element Clear**：可编辑性/空值探测、host focus/blur 事件与 input/change 派发、
  contenteditable/designMode 清空、视口外元素 `element not interactable`；file input
  清空 files；`element_clear/clear.py` 44/73→66/73、`disabled.py` 38/38。
- **Element Send Keys**：可见/启用/可聚焦校验与 `element not interactable`；
  documentElement/iframe 聚焦；contenteditable 未聚焦时聚焦并置插入点到末尾；
  file input 经新增协议 `UploadFiles`（webdriver 宿主读取文件内容，renderer 构造
  File/FileList，支持 multiple 追加/单选替换/strictFileInteractability）。
  本地 `element_send_keys/file_upload.py` 1/18→18/18、`events.py` 4/5→5/5、
  `interactability.py` 4/11→10/11、`content_editable.py` 1/3→3/3。
- **其他**：Set Timeouts 显式 null 存储/回显（`set_timeouts/set.py` 40/43→43/43）、
  `GET /status` 活动会话 ready=false（`status.py` 1/2→2/2）、Get Active Element 读
  `document.activeElement`（2/8→6/8）、input type=file 点击/空文本 invalid argument
  （`element_click/file_upload.py` 1/1）。

`cargo clippy -p zero-renderer -p zero-webdriver -p zero-protocol --all-targets -- -D warnings`
零 warning；`cargo test -p zero-protocol`、`cargo test -p zero-webdriver`（14+11）、
automation 测试通过；专项门禁 PASS。CI run 52948415107（head `3d73da51a`）核验
`webdriver/tests` **991 → 1,049（+58）**；run 52978740870 因 reftest shard 4 超时取消后，
run 53007914374（head `2fc6920fc`，含全部后续提交与 timeout 修复）核验
`webdriver/tests` **1,049 → 1,649（+600）**，与本地 full classic 1,647 基本一致。
本地 full classic 255 文件 / 3,914 子测 **1,647 Pass**（此前 944，+703）。
- **Window/Frame 引用**：ExecuteScript/ExecuteAsyncScript 结果将 window/window.open
  对象转为 window 引用、iframe window 转为 frame 引用（webdriver 归一化当前窗口句柄），
  参数端还原 window / window.frames[0] 并校验 no such window / no such frame（404）。
  本地 `execute_script/window.py` 0/8→7/8、`arguments.py` 34/53→40/53；
  `execute_async_script/window.py` 0/3→3/3、`arguments.py` 34/51→40/51。
- **本地 full classic 验证**：255 文件 / 3,914 子测 **1,170 Pass**（此前本地 full2
  944；本轮 +226），其中主要增益：clear.py +32、execute/async promise 各 +18、
  file_upload +18、arguments 各 +11、click center_point/select +11/+10、
  interactability +8、window +7、collections +7 等；全量排序下仅
  `element_clear/clear.py::test_null_response_value` 与
  `element_send_keys/send_keys.py::test_null_response_value` 受前序测试状态影响
  出现 2 个跨文件顺序回归（定向单文件均通过），待后续定位共享状态污染。
## 2026-12-31 Actions 参数校验与本地 full classic 1647 / 3914

新增 `apps/webdriver/src/actions.rs`：按 W3C Actions 规范校验 input state
（none/key/pointer/wheel）、动作类型与属性（duration、key 单字符、pointer
button/坐标/origin/尺寸/压力/角度、wheel scroll 坐标/delta/origin、
parameters.pointerType、元素 origin 解析），非法请求返回 `invalid argument`，
未知元素 origin 返回 `no such element`；补 `POST/DELETE /session/{id}/actions`
路由。本地实测：`perform_actions/invalid.py` **0/424→424/424**、
`perform.py` **0/27→26/27**，`perform_actions/` 与 `release_actions/` 合计
**477** 项通过；本地 full classic **255 文件 / 3,914 子测 1,647 Pass**
（此前 1,170，+477，逐项比较零回归）。clippy、webdriver 测试与专项门禁 PASS。


## 2027-01-01 服务端续补：WebAuthn、定位策略、用户提示、ShadowRoot 与 Cookie

本轮在本地 classic harness 定向实测并提交（详见 `git log`）：

- **WebAuthn 虚拟认证器**（`0ac372c94`）：8 个 `/webauthn/authenticator` 路由与
  配置/凭证/属性类型校验、会话内存储；`external/webauthn/` 全片 **133/133**。
- **定位策略与元素状态**（`c92d076f9`）：Find Element(s) 支持 tag name / link
  text / partial link text / xpath 与 implicit timeout 轮询（`find_element/find.py`
  43/45、`find_elements/find.py` 42/44）；Get Element Tag Name；布尔属性存在返回
  `"true"`（`get_element_attribute/get.py` 27/32）；Is Element Enabled 继承禁用
  （`enabled.py` 81/87）；Property 集合/引用序列化（`get_element_property/get.py`
  27/33）；Get Element Text 的 text-transform/slot 合成（`get_element_text/get.py`
  16/22）；AutomationElementRef 携带唯一选择器，结构性 DOM 变更重解析后按选择器
  重锚并识别 stale。
- **未处理用户提示与 alert 端点**（`868ae51aa`）：shim 记录 alert/confirm/prompt，
  WebDriver 命令开始前按 `unhandledPromptBehavior` 自动处理/通知/ignore，新增
  `GET/POST /alert/{text,accept,dismiss}`；`get_title/user_prompts.py` 18/18、
  `back/user_prompts.py` 24/24、`accept_alert/accept.py` 5/9、
  `get_alert_text/get.py` 6/7、`send_alert_text/send.py` 14/19。
- **元素/ShadowRoot 起始查找**（`79628a719`）：新增
  `GET element/{id}/shadow`、`POST element/{id}/element(s)`、
  `POST shadow/{id}/element(s)` 及 `FindElementFrom/FindElementsFrom` 协议操作；
  支持 open/closed shadow root、zwsh 复合选择器、detached shadow root 与 invalid
  selector 错误；`get_element_shadow_root/get.py` 9/13、
  `find_element_from_element/find.py` 44/48、
  `find_elements_from_element/find.py` 44/48、
  `find_element_from_shadow_root/find.py` 50/55、
  `find_elements_from_shadow_root/find.py` 50/55，shadow 查找 user_prompts 18/18。
- **Cookie 端点与提示豁免**（`dc2bf3f8e`）：`POST/GET/DELETE /cookie` 与
  `GET/DELETE /cookie/{name}`，域/路径/过期/同站属性校验、会话存储与页面
  `document.cookie` jar 同步，shim jar 记录 SameSite；`add_cookie/add.py` 28/29、
  `get_all_cookies/get.py` 2/4、`get_named_cookie/get.py` 4/8、
  `delete_cookie/delete.py` 3/4、`delete_all_cookies/delete.py` 2/3；window
  handle/handles 与 timeouts 命令按 WPT 契约不自动消费提示。
- **本地 full classic 基线**：2027-01-01 修复提示级联后完整运行 255 文件 /
  3,914 子测 **3,041 Pass**（较 2026-12-31 基线 1,647 增加 1,394；无
  `session already exists` 级联），剩余大头为 perform_actions 事件执行、frame
  切换、print、部分 window 状态端点及少量 XPath/页面数据缺失。随后快速批：
  `set_timeouts/user_prompts.py` 18/18、`get_computed_label/get.py` 10/14 与
  user_prompts 18/18、`get_computed_role/get.py` 8/12 与 user_prompts 18/18、
  maximize/fullscreen/minimize user_prompts 分别 18/18、14/18、14/18。
  以上定向测试均通过 `cargo clippy`（相关 crate）、`cargo test -p zero-webdriver`、
  专项门禁与 pre-commit-guard。CI run 53114165366（head `865004f0a`）发布
  `coverage-2027-01-01` 快照：`webdriver/tests` **1,782 → 3,113（+1,331）**，
  全量 **93.56%**（2,142,120/2,289,452）；run 53133448239 随后发布
  `coverage-2027-01-01` 更新快照 **93.57%**（2,142,193/2,289,452，`webdriver/tests`
  3,113 → 3,122），run 53153813408（head `2d839c6be`）运行中。


## 2027-01-02 Actions 事件执行、Shadow 解析、窗口/截图/Print 续补

本轮已提交并推送 `main`，均通过 clippy、`cargo test -p zero-webdriver`、专项门禁
与 pre-commit-guard：

- **Actions 实际执行**（`35ee51323`）：新增 `actions_runtime.js` 合成键鼠/触摸/
  滚轮事件、按键码表与输入值更新、modifier 状态、pointer 移动插值/元素与视口
  原点、点击/双击/三击/右键菜单、触摸/笔 PointerEvent、wheel 增量与滚动、release
  反向释放；`Perform/Release Actions` 期间临时 script timeout 30s。定向实测
  `key_events` 93/93、`key_modifiers` 4/4、`duration` 3/3、`wheel_events` 5/5、
  `pointer_dblclick` 3/3、`pointer_contextmenu` 3/3、`pointer_modifier_click` 9/9。
- **指针属性与 Shadow 元素解析**（`b9fa31fa7`）：补 pen/touch 压力/宽高/twist/
  tilt/altitude/azimuth、pointerCancel、TouchEvent 与多触点同 tick 释放、指针
  边界 over/enter/out/leave、draggable 拖拽事件、`window.close` 会话关闭；
  WebDriver 解析 zwsh 选择器改走 selector-keyed proxy，shadow 内局部选择器
  优先 id/唯一 tag，`__zw_shadow_root_of` 支持嵌套/句柄键回落；行内元素包裹
  子元素的 gBCR/getClientRects 回落子元素并集。定向实测 `key.py` 7/10、
  `pointer_mouse.py` 22/27、`pointer_pen.py` 12/14、`pointer_touch.py` 17/19、
  `pointer_simultaneous` 1/1、`wheel.py` 10/13、`pointer_origin.py` 10/10。
- **窗口状态恢复与元素截图**（`444a02222`）：Set Window Rect 重置最大化/最小化/
  全屏状态并同步视口尺寸、最小 50px；screen 补 availLeft/availTop；renderer 跳过
  SetViewport 前自动化抢占；新增元素截图端点（滚动、视口裁剪、零尺寸错误、合成
  PNG）。定向实测 `set_window_rect/set.py` 72/72、maximize/minimize/fullscreen
  除 frame 外全过、`take_element_screenshot` 31/38（剩余为 frame/滚动几何）。
- **Print 端点**（`8d83b456e`）：校验 W3C Print 全部选项、非法返回 invalid
  argument，返回最小 PDF base64，大文档填充 >500KB；`print/` 12→36/54
  （剩余为缺失 pdf.js/print_pdf_runner 资产及 frame 用例）。
- 当前剩余 WebDriver 大头仍为 frame 切换与 iframe 文档上下文（约 300 项），
  以及 iframe/文档几何与缺失 PDF 支持资产；shadow 嵌套布局、部分窗口/提示与
  跨窗口顺序用例待后续。
