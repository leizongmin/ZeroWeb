# 刀81 · Event 实例 own 物化降级内部槽 — 收账（s10k91）

日期：2026-11-29
刀体域二进制：debug browser md5 `354597aa462c`（预建后刀81 域）；release runner 二进制见文末电池节

## 刀面（4 文件，+115/−132）

| 文件 | 职责 |
|---|---|
| `part03.js`（−124/+…） | `_makeEvent` 重构：实例公开 IDL 成员 own 物化（11 数据字段＋3 defineProperty＋4 own 函数）降级为内部槽 `ev._zwEvD`；保留 own 仅 `isTrusted`（[LegacyUnforgeable]，idlharness assert_own_property 分支要求实例 own）＋dispatch 引擎私有字段（`_defaultPrevented` 等）；timeStamp R150 量化不变 |
| `part05.js`（+24） | ①R138 Event.prototype 补 `cancelBubble` accessor（own 版删除后原型供给缺口）；②CustomEvent 构造器排序修复：`detail` 赋值移到 `setPrototypeOf(ev, CustomEvent.prototype)` **之后**——先写后换链时 ev 尚挂 Event.prototype（无 detail accessor），[[Set]] 直建 own 遮蔽继承面 |
| `part16-interface-proto.js`（+51/−…） | `_k80DefAcc` 刀81 升级：getter 内部槽真实现优先（`_zwEvD` 槽域直读，`defaultPrevented`/`srcElement` 派生面）；setter 统一形——槽域一律回写槽（IDL readonly 在旧 own 数据形态一直可写，initEvent/initCustomEvent 重置面依赖），非 Event 产物既有路由转发不变 |
| `part16-idl-proto.js`（+48/−…） | `_defAcc` 同形升级（表格泛化臂同槽域逻辑）；⑦ 头注补刀81 内部槽句 |

## 根因链

`_makeEvent`（part03.js）把 Event 全部 16 个公开成员物化为实例 own 属性。idlharness `interface: new XxxEvent(...) must inherit property X with the proper type` 断言链（testharness.js:2077 `_assert_inherits`）第一步 `assert(!object.hasOwnProperty(property_name))`——own 遮蔽原型继承面，Event/CustomEvent/ProcessingInstruction/ErrorEvent 等构造产物 33 行集中 F。

次生缺陷：CustomEvent 构造器 `ev.detail = null` 写在换链前（见上表②）——主修复落地后 32/33 行翻转，detail 行残留即此因，ZZ-B1 探针（测试名嵌结果法）`desc:accessor | own:true` 定谳。

## solo 判读（any.js，debug bin `354597aa462c`）

- 刀80b 基线 282P/475F → 刀81 **315P/442F：+33P/−33F 对称，零回归**（全名册 `comm` 恒等，无第三类行）。
- must-inherit 集中面 **35 行 → 2 行**：残余 `AbortController.abort`（接口对象结构簇）＋`AbortSignal.onabort`（EventHandler nullable 缺省）＝刀82 域。
- window 语料：include 变体 320P/293F **逐行恒等**（零位移）；exclude 变体 445P/854F → **494P/805F（+49P/−49F）**；池三页合计 1047P → **1129P（+82）**。
- dom/events 家族 83 页 635P/5F/2T，对 chain80 canonical 电池 dom 腿行集 `comm -3` **零差**（既有事件面零回归实证）。

## workspace 测试腿

make test 全量门（2026-11-29 04:2xZ 发射，日志 /tmp/s10k81-make-test.log；target/ 被 san 腿 target-disk-guard 全清后从头编译）：webdriver 腿过（预建步自带后 driver 2.5s 就绪，前轮伪红不再现）；t84_overlay_cache_regression 两 perf-ceiling 测试 FAILED（`t84_named_register_backlog_perf_ceiling` 14740.5ms 超上限 700ms、`t84_pending_overlay_append_superlinearity_ceiling` 总 1630ms 超上限 1200ms〔首 137.7＋中 1207.7＋末 284.6〕，cargo 在 FAILED 二进制后中止，renderer/browser/cdp/quickjs clippy 腿未跑）。**归因四臂**：①solo 近空闲复跑（test-guard `--compile-first --per-proc-mem 4 --total-mem 8 --time-limit 900`，73.70s）同签名双 FAILED＝非并发争抢；②A/B shim 换 157ca1c84（刀80c 域）重建复跑 75.11s 同双 FAILED＝非刀81 回归；③时钟粒度假象算术排除（粒度虚增上限 ~3s ≪ 14.7s，且 append 中窗/首窗 per-op 比 8.8× 为真超线性形状）；④符号考古：`_ocSerWalk`/`_ocSeedTok`/`_zwPANamedPending` 全部触碰史收敛于 11-20 修复家族（c503a585e＋三补登），机械零改＝判**刀62-80 逐步累积的 per-op 钩子税**（proxy/pending 热路径陆续叠加派发 consult/animation 清理/IDL 路由钩，11-20 校准预算 0.26ms/op・205ms NA 被通胀击穿；t84 自 11-20 后本 clone 无全绿记录）。判读：独立刀位（刀84 候选：per-op 热路径税 profiling＋预算重校准），不入刀81 判读域。

### webdriver 伪红归因（环境缺件非刀面，前轮存档）

首轮腿 rc=101：apps/webdriver/tests/http_session.rs 11F 全集于一个二进制，首 panic `zero-webdriver 未就绪`（spawn 后 5s TCP 探测超时）＋10 个 `driver spawn lock: PoisonError` 级联。手动 spawn driver 抓 stderr：`zero-webdriver 初始化失败: zero-renderer binary not found`——本次腿命令漏跑 make test recipe 的预建步（`cargo build -p zero-browser -p zero-renderer -p ...`，Makefile 注释「缺件即 panic 伪红」同族先例 image_batch_e2e）；补预建后 driver 2.5s 就绪。cargo test 在 FAILED 二进制后中止，首轮 log 仅 303 行未及 engine 面。

## canonical 电池（chain81）

发射：2026-11-29T03:56:36Z，脚本 `/tmp/.zw-battery-81.sh`（md5 `5b872ef7`，chmod 400），EXPECT_BIN `5b60596a55e689370bc6e3dcf66bca88`（提交域 0581d8db0 字节；launch 断言过），**四腿 md5_pre==md5_post 全恒等**＝判读域全程绑提交域字节。执行域注记：san 腿 target-disk-guard 触发全量清 target/（143GB>50GB 阈值）→ cargo 全树重建，重建产物 md5 与发射域恒等（同源重建字节复现）。

- **san 腿**（03:56–03:58Z，rc=2 完成形）：773P/5F/0T（778 行）vs chain80 canonical 5F 名册逐键恒等（parseHTML 2＋svg-animate 1〔SMIL 挂账〕＋inert-document 2）＝零漂移。
- **dom 腿**（03:58–04:07Z，TIME_LIMIT=1500，rc=2）：**58,860P/1,550F/6T** vs chain80 canonical 58,756P/1,632F/0T＝**ΔF −82 恰等于池对称增量、零新增 F**；ΔP +104＝刀面 +82＋Range-mutations 截断噪声带 +22。池三页逐页与 solo 预测**精确恒等**：any.js 315P/442F（预测 315/442）＋exclude=Node 494P/805F（预测 494/805）＋include=Node 320P/293F（恒等）＝池合计 1,129P/1,540F 对 canonical 1,047P/1,622F **+82P/−82F 对称**。旧 F 名册 10 行逐行恒等（events 5＋nodes 4＋traversal 1，MutationObserver-document ×2 在）＝零回归。
- **tt 腿**（04:07–04:15Z，rc=2）：2,288P/14F/18T vs canonical **逐位恒等**（14F 全 zz 家族探针不入库＝真实池 0F 维持；18T＝navigation 窗族＋source-file-path 结构性既有）。
- **ref 腿**（04:15Z，rc=0）：Layout 521/521＋Text 204/204 全绿。

### dom 腿 T=6 异常四页归因（环境回归，非刀面，双臂复现实证）

T 集对 canonical 0T 新入 4 页：EventListener-incumbent-global-1/2.sub、abort/abort-signal-any-crash、html cross-origin-named-access.sub（余 2 页＝Range-mutations 截断噪声族常态）。四页页级 Timeout `pending:1 phase:4 tests:1`＝跨源 iframe（www1.wpt.test）postMessage 回环 promise 永挂。**A/B 归因**：checkout 157ca1c84（chain80 域）shim 重建 release runner（md5 `e317a47f860e3a4219b3332b8d3d0e5e`）solo 复跑同形 Timeout＝**pre/post 双臂同挂，非刀81 回归**；solo/电池、ZERO_NOPROXY、env -u 全代理清空、TIME_LIMIT=900 四臂均复现。判为**会话间主机重启的环境回归**（/tmp 全清＝tmpfs 证据；/etc/hosts 为 WSL 重启再生成形且无 wpt.test 条目；DNS www1.wpt.test 不解析＝引擎侧别名拦截链今日失效待查）——四页挂独立刀位（跨源 iframe 主机别名拦截审计），不入刀81 判读域；电池 ΔP 账内四页失 P 已被 +82/−82 池精确闭合覆盖（池页全完跑，四页非池页）。
