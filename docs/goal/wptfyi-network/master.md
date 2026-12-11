# Fetch 与网络安全策略控制面

**2026-12-11 · Active**。DC-1 已落账（17 目录账面 6,005/45,017；目标净增 ≥33,000，验收 ≥38,562）。DC-2 分片一落地（gen 端点族 shim 14 端点 1:1 + worker 形态按名排除 + 页锚保真，CSP gen 真面 2P/22F→14P/10F）。分片二刀⑤+刀③ 落地（15:04 release，T15–T18 终验，见 evidence/2026-12-10-dc2-knife5-cookie3-validation.md）。刀①② 落地（2026-12-11 午后，T21/T21b 终验，见 evidence/2026-12-11-dc2-knife12-csp-violation-redirect.md）：刀① script 车道 CSP 阻止臂 violation 改 shim 阻止时点派发（webview wire `csp-script-src-blocked` 三字段＋part01 settleFetch `setTimeout(0)` FIFO 经 `__zw_dispatch_securitypolicyviolation` document 站——宿主队列轮尾派发对 promise_test 后置轮永不达＝gen script-tag blocked 臂零事件假红根因）；刀② 重定向 hop `__zw_fetch` 调用补传 arg12 车道旗标（此前 hop 无旗标回落 check_connect——`script-src 'self'` 页 swap-origin 301 目标 www1 漏检 take=allowed 假过）。T9 面 script-tag 双页 **14P/10F→24P/0F**（+10P/−10F，P2F=0，EXIT=0）；script-src 78 案样本（刀① binary，loadavg 47 噪声窗）逐子测试对基线 **F2P=6 P2F=0**，sri_hash/strict_dynamic 18 项 Timeout 摆转初判负载噪声、空闲复跑挂账；webview csp_gate 钉组 15P＋1 既有红（`csp_connect_gate_blocks_fetch_sh1_m2s5`——pathspec stash 基线副本同败实证非本刀回归，归因挂账）。刀⑤b 落地（18:20 release，T19b 终验）：img-tag 全 face 修复＝JS settle wire 缓存（part03 写 `__zwImgWireByUrl5277`、part05 `_zwImgSourceWire5277` 三消费站统一读——decode payload 从 host 重取空回显换真实请求回显）+ img dispatch 元素 referrerpolicy 改 `_zw5277Attr` handle 双形态读（IDL 反射对 handle 形元素抛 TypeError 致属性恒不消费）+ fetch 启动 stable-state `_defer` 延步（HTML #updating-the-image-data）＋**lenient originOnly 订正**（M4-S25 遗留 https→http 宽化三发射点改真实 scheme origin——net-api M2-S3b 页锚对齐后宽化本为 no-op，nongen https 页锚 `self.origin` 断言面翻红；meta-tag-in-svg-image + link-rel-prefetch 两案顺带复绿）。referrer 全通道 166 案 **1113P/447F→1457P/103F/3T（+344P F2P=344 P2F=0）**；净 API 五电池复跑：cors **382P/15F/1T**（T15 380P/17F——+2P/−2F 两连跑稳定，cors-filtering 7→5，归属未定谳〔本刀时序副作用或 T15 单次波动〕，零 P2F）、redirect 594P/30F、http-cache 124P/14F、websockets 741P/0F、csp gen 样本 14P/10F——后四者逐位持平。刀⑤c 落地（2026-12-11）：dynamic import() 元素 referrerPolicy 三层穿参（shim `__zwActiveScriptRp` 槽镜像 s340 credentials → v8 `DynamicImportResolver` 5→6 参锁外读槽 → webview `compile_module_contract` referrer_policy → `__zw_lp` 标记 → runner `route_script_subresource_script` gen 臂消费，标记不剥离同 s124）；req.attr 64F→3F，referrer 全通道 **1457P/103F/3T→1518P/42F/3T（F2P=61 P2F=0）**，T20/T20R2 复跑逐位相同；净 API 五电池（cors/redirect/http-cache/websockets/csp gen）逐位持平 0 flip；P2F 审计配对二进制（pathspec stash 基线副本重建＝T19b 逐位同账）见 evidence/2026-12-11-dc2-knife5c-dynimport-policy.md。**刀⑥ T10 判读收口＋sri 回归根因刀落地（2026-12-11，part03.js 双点）**：T10 空闲复跑（t21c）推翻噪声假设——14 项 Timeout（sri_hash 8＋strict_dynamic 6）＝刀k270（6f7bbb78a，wptfyi-html 流 s336 刀）真回归，探针＋计数器双 binary 定谳（宿主 CSP 门两态均放行＝「阻止消失」假设死；分叉＝k270 S2 把外链体求值异常从「沿 .then 链 reject→catch 臂元素 error」改道 report the exception 后，体 `document.currentScript` 恒 null 的 TypeError 不再落元素 error→页无 settle）；修法两刀同窗仅触 part03.js——①`_zwExecFetchedImpl` 补 s341 currentScript 栈窗（push/finally pop，体求值成功 postMessage 链活）②s110 `_zwInit96` 投影 integrity 内容属性（part01 M2-S7 门消费，失配 reject→元素 error）。T22 验证：sri_hash 2P/2F/8TO→**8P/4F/0TO**；strict_dynamic 回归 6/6 翻绿且超基线（F2P +6）＋parser_inserted 两页（基线/k270 均整页 TO）新 settle 12 子测；script-src 78 案对基线 **+24P/−12F/−1TO 零 TO 回归零意外翻转**（P2F=2＝no-integrity/partially-matching 真浏览器同形）；gen T9 24P/0F、referrer 1518P/42F/3T、cors 382P/15F/1T、redirect 594P/30F、http-cache 124P/14F、websockets 741P/0F **六面逐位持平**；engine libtest 对 HEAD~1 配对恒等（4639P/38F 失败集 diff 空＝单测零回归，38F 为 HEAD 既有红集）。见 evidence/2026-12-11-t10-verdict-k270-sri-regression.md。**mixed-content gen 导入落地（2026-12-11，`75797908d`，单文件 testharness.rs）**：MIXED_CONTENT_SUBDIRS 扩 gen/top.{http-rp,meta}/{opt-in,unset} 三 leaf＋ported-origin 谓词扩 mixed-content/gen/（.https 页锚 8444）；探针基线 **42 页 230 子测 P=138 F=86 T=6**（release k4-mc）。判据链解码定谳：mixed gen `checkScheme=true` 全案硬编码→http origin testUrl 走 check-scheme，**http 明文到达 no-op→blocked 臂无门时 vacuous pass**（入账零 P2F 风险无判别力）、upgraded 臂 honest fail 有判别力、swap-scheme blocked 臂 got=upgraded＝重定向前 mixed 检查缺失诚实 fail（fetch/xhr/script/picture 24F＝connect 车道 mixed 门刀全量 F2P 面且对 vacuous pass 零翻转）；link-css-tag 全过＝shim 既有 `_ssMixed` 门有效；BAMC 政策不注入维持（opt-in/unset 判据全等）。见 evidence/2026-12-11-knife4mc-gen-import-probe.md。**刀④ preflight 后 3xx verdict 收账（2026-12-11，并行流）**：cors-preflight-redirect "after preflight failed" 5F 定谳＝**pin 语料过期预期，非引擎缺陷，销刀面**——上游 651ffcb03（2026-09-12，whatwg/fetch#204 系移除 preflighted request redirect error override）已改该族 expect follow/resolve，pin `315976933` 早于变更仍持旧 reject 预期；现 spec 全程 trace＝重定向回 main fetch 触发目标重预检（Location 重放 allow_headers→ACAH 覆盖，max_age=0 cache 不命中）→终响应 ACAO `*`＋credentials same-origin 过 CORS check resolve；基线三证＝chrome 160 tip corpus 四 global `c=[10,10]`（wpt.fyi 2026-12-10）＋Firefox m-c ini 五案 `expected: FAIL`（resolve 形）＋我方 cors-redirect-preflight 30/30 重预检臂即现行语义；fixture 同形核查（actual 分支 ACAO `*`＝上游原样）排除 fixture 假设。处置：不修引擎，5F 记真语义形，语料刷新挂 runner 通道全局决策。见 evidence/2026-12-11-knife4-preflight-redirect-verdict.md。**mixed-content connect 车道 mixed 门刀落地（刀mixed-1，2026-12-11，`764534226`，part01.js+part03.js）**：_zwFetchMainImpl scheme dispatch 后置门——https/wss 页对 http/ws 初始请求拒 network error（漏斗面 fetch/async XHR/sendBeacon/classic-script；img/stylesheet 既有门豁免＋`_zwImgMixedGateDepth` 全形态 img 豁免窗，crossorigin 形 img 不入 no-cors 旗标但属 optionally-blockable；重定向跳不复检＝spec 检查施于初始请求）＋part03 同步 XHR 臂独立同规门（直调 __zw_fetch 绕漏斗）。T-mc2：mixed gen 42 页 **138P/86F/6T→156P/68F/6T（+18P/−18F，P2F=0）**——fetch/xhr/script-tag blocked swap-scheme 18F 全消；首刀 img 误拦 6F（crossorigin 形不走 no-cors 旗标）经豁免窗回位；picture 独立装载路径绕漏斗（6F 挂升级刀面）。回归五面零差：csp gen T9 24P/0F、websockets 741P/0F、cors 398 子测对刀前 k4-sync 逐位恒等（mode-no-cors/xhr 10F＝刀前既有＋兄弟流新语料面）、referrer gen/top.http-rp 530 子测对 t20 账切片逐位恒等、secure-contexts 4T＝popup/worker 管道形态非门面；shim 34 part 拼接 node --check 过。见 evidence/2026-12-11-knife-mixed-gate-connect.md。
**卡点** ① CSP blocked 臂 violation 事件与 ② 重定向链 CSP 复核已随刀①② 落地（T5 面 136F 残余＝worker/worklet/sharedworker 页族 runner 无 worker 管道基建缺口〔T10 gen 同款排除预选待扩〕＋generic-0_1 effectiveDirective 1F 真引擎面）；③ sri 页残 4F 定性（crossorigin×2＝语料通道字面模板 URL 未展开、no-integrity/partially-matching＝M2-S7 any-match 语义真实浏览器同形）＋CSP hash 响应校验引擎面候选（CSP3 match hashed source to response，T22 探针证引擎未实现）；④ workspace 级门禁仍被兄弟流 runtime.rs 半成品阻塞（全检查走定向 `-p` 形），webview libtest 新增既有红 `csp_connect_gate_blocks_fetch_sh1_m2s5`（clean HEAD 同败，fetch 错误 wire resolve/reject 契约面，归因挂账）。referrer 残面 42F 重分类维持（T20 判别）：document.referrer 引擎面 12F＋css-integration 18F＋generic 12F。
**下一步** mixed-content upgrade 通道刀（img/audio/video downgrade upgraded ~28F＋media same-https redirect 允许臂＋picture 装载路径 mixed 复检 6F）→ beacon/object/wss 通道余量（beacon 投递 5F、object 取回 2F、wss 连接 3F；svg-a/link-prefetch 6T 挂 iframe/预取管道刀）→ document.referrer 12F engine 面候选刀 → CSP 未导入目录 worker 形态排除预选 → xhr/cookies/websockets 余量；DC-3 全量对账（验收 ≥38,562）。

[执行契约](../wptfyi-network.md) · [95% 冲刺计划](../../compat/wptfyi-95-plan.md)

| 里程碑 | 状态 | 缺口与证据 |
|---|---|---|
| DC-1 基线与试跑 | ✅ 2026-12-10 | 三通道试跑 + 夹具五维对照落证；固定 revision/commit/执行路径/按路径差额归档 [evidence/2026-12-10-dc1-baseline-trial.md](evidence/2026-12-10-dc1-baseline-trial.md)（本地 evidence，不入库；长期结论在此） |
| DC-2 按簇收敛 | 进行中 | 分片一 ✅（gen 端点族 shim + 记账完整性 + 页锚保真，T9 14P/10F 真面）；分片二刀⑤⑤b⑤c+刀③ ✅（referrer gen 导入+Referer 链，全通道 1518P/42F/3T）；刀①② ✅（CSP script 车道 violation 即时派发＋重定向链旗标透传，T9 面 24P/0F 终验）；sri 回归根因刀 ✅（T10 真回归修复＋SRI/currentScript 补齐，script-src 样本净 +24P，六面跨簇逐位）；mixed-content gen 导入 ✅（`75797908d`，探针 42 页 138P/86F/6T，vacuous-pass 判读收口）；mixed-content connect 门刀 ✅（`764534226`，+18P/−18F P2F=0，五面零回归）；分片序余量：upgrade 通道刀 → beacon/object/wss 余量 → document.referrer 12F → CSP worker 形态排除 → mimesniff 引擎面 → xhr/cookies/websockets 余量；刀④ preflight 后 3xx ✅ 判读收账销面（pin 语料过期预期非引擎缺陷，5F 记真语义形） |
| DC-3 全量对账 | 待执行 | 验收线 ≥38,562 项通过；weekly coverage 快照对账 |

试跑计数（2026-12-10，pin `315976933`）：

- net-api cors 样本：37 案 377P/22F（预检面 166 子测试 161P/5F，5F = preflight 后 3xx 重定向未 reject；拒绝臂 cors-preflight-star 全过）〔ZW `228828199` / release `9e63bcf35885d589`〕
- net-api redirect 样本：39 案 592P/32F；http-cache 样本：13 案 124P/14F（stash 动态响应面工作；206/PATCH 缓存语义归 47 号 http-cache）
- net-api websockets 全通道：211 案 741P/0F（wss 变体 360 子测试全过 = 内嵌 TLS 端点真实通道）
- csp script-src 样本：126 案 172P/433F/24T（violation 事件语义 136F = DC-2 引擎刀面；effectiveDirective 错配实证）〔shim 前〕
- csp gen/top.meta/script-src-self：shim 前 26 案 30P/201F/3T（30P 为 worker 形态平凡通过）；**shim 后（T9）2 案 14P/10F**——allowed 臂判据+violation 空数组全过、blocked 臂 take 判据过而 violation 6F、swap-origin 重定向链 4F〔ZW 本轮 / release `39922cdc67829901`〕
- mixed-content 全通道：2 案 0P（通道近零贡献，主增量在 gen/ 380 文件 2,264 子测试，gen 端点族 shim 已落，待导入）
- referrer-policy 通道基线：37 案 1P/31F/9T（generic 判据 helper 链缺口）；gen/ 语料已导入（11 变体目录 1,001 页 + 184 sidecar，pin 同族 `315976933`，**未接线**——Referer 刀⑤前置，伪过形态解码见 evidence 分片二节）

碰撞记录（2026-12-10 本轮，两条均按「记入不硬解」处置）：

- 主 clone 索引存在两文件未合并态（`apps/renderer/src/automation.rs`、
  `runtime.rs`，both-modified 三段全在，工作树含 +313 行兄弟流 T71 measure-ctx
  工作＋少量冲突标记；origin/main 无此内容 0 命中）——他流未推送的在制品，
  原样保留不触碰，不提交不入账；本仓后续轮次操作索引时须绕开（本仓 commit 走
  pathspec 形、远端集成走 ff-only）。
- wpt-runner 单测既有红 3 条（`delivery_marks_page_units_inlined_not_harness_s261`
  /`inline_delivery_passthrough_attrs_keeps_data_run_type`/
  `inline_local_scripts_inlines_data_url_script_r5388`，336P/3F）：断言特征 =
  内联投递保留 `src` 回灌，与 main 已落 刀k269（`228828199` 内联投递 src URL
  保真）行为一致——该刀后的过期期望，非本分片改动面（本分片 diff 不触内联投递
  路径；本分片新增 7 测试全绿）。归刀k269 系列修正测试期望。
  〔11:41 更新：索引 UU 态已按零丢失清理——`git restore --staged` 两路径，
  工作树冲突标记与 stash@{0} 原样未动，commit 通道解锁；上文「绕开」约束对
  索引不再需要，对 apps/renderer 两文件内容仍有效。〕

遇到共享写面时，记下对应 goal、文件、归属和可继续的独立切片。

碰撞记录（2026-12-11 sri 回归根因刀轮新增一条）：

- 同任务双续轮实例并行汇合（~12:0x–12:1x）：本流实例完成勘根＋修复＋T22a–c，
  另一续轮实例在同一工作树以同一修复版二进制跑 t22d 六步电池链＋补 master.md/
  evidence 账；t22e 目标的两支重复 referrer（jobs 8）被其按孤儿清理（EXIT
  143/144 两次失败即此因）。两实例工作面互补零互踩（同一 part03.js 修复只
  有一处未提交态），账以合并后的本条为准。教训：Rally 续轮重启前先 pgrep
  claude＋查 /tmp 产物 mtime 与并行链，勿复跑已覆盖面。
