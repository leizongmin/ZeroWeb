# Fetch 与网络安全策略控制面

**2026-12-10 · Active**。DC-1 已落账（17 目录账面 6,005/45,017；目标净增 ≥33,000，验收 ≥38,562）。DC-2 分片一落地（gen 端点族 shim 14 端点 1:1 + worker 形态按名排除 + 页锚保真，CSP gen 真面 2P/22F→14P/10F）。分片二刀⑤+刀③ 落地（15:04 release，T15–T18 终验，见 evidence/2026-12-10-dc2-knife5-cookie3-validation.md）。刀⑤b 落地（18:20 release，T19b 终验）：img-tag 全 face 修复＝JS settle wire 缓存（part03 写 `__zwImgWireByUrl5277`、part05 `_zwImgSourceWire5277` 三消费站统一读——decode payload 从 host 重取空回显换真实请求回显）+ img dispatch 元素 referrerpolicy 改 `_zw5277Attr` handle 双形态读（IDL 反射对 handle 形元素抛 TypeError 致属性恒不消费）+ fetch 启动 stable-state `_defer` 延步（HTML #updating-the-image-data）＋**lenient originOnly 订正**（M4-S25 遗留 https→http 宽化三发射点改真实 scheme origin——net-api M2-S3b 页锚对齐后宽化本为 no-op，nongen https 页锚 `self.origin` 断言面翻红；meta-tag-in-svg-image + link-rel-prefetch 两案顺带复绿）。referrer 全通道 166 案 **1113P/447F→1457P/103F/3T（+344P F2P=344 P2F=0）**；净 API 五电池复跑：cors **382P/15F/1T**（T15 380P/17F——+2P/−2F 两连跑稳定，cors-filtering 7→5，归属未定谳〔本刀时序副作用或 T15 单次波动〕，零 P2F）、redirect 594P/30F、http-cache 124P/14F、websockets 741P/0F、csp gen 样本 14P/10F——后四者逐位持平。
**卡点** 刀⑤残面仅余 script-tag-dynamic-import：req.attr 64F + top.http-rp 单案 8——单案勘根定谳（evidence/2026-12-10-dc2-knife5b-imgtag-attr-origin.md §5）：通道 = Rust `ScriptSourceFetcher`（`__zw_compile_module` 宿主回调）→ runner `wpt_data_script_fetcher_with_stash` 的 `compute_module_referer` 只消费文档政策（ambient unsafe-url → 全 URL 外发），data:-wrapper script 元素 referrerpolicy attr 未穿入；修复 = 元素政策自 script dispatch 穿 module fetcher（shim 槽位 → prelude `.call()` 穿参 → webview 回调 → runner script 臂），跨 script-sandbox/webview/runner 三层签名。其余残面＝既有 nongen 刀面（css-integration 18F、generic 单案族、top.http-rp 余量，T17 基线原样）。后续刀序：① CSP blocked 臂 violation 事件缺失（T9 6F；T5 面 136F 同源——**本流 15:5x 认领**，t5/t9 失败面重分类：136F 大头＝worker/worklet/sharedworker 页族 runner 无 worker 管道基建缺口〔T10 gen 同款排除预选〕，真引擎面＝gen script-tag 零事件 6F＋generic-0_1 effectiveDirective 1F）；② 重定向链 CSP 复核缺席（swap-origin 4F）；④ preflight 后 3xx 未 reject（T1 5F）；⑥ Referrer-Policy 投递四面与 ⑦ iframe/srcdoc 上下文挂 ⑤ 后。workspace 级门禁被兄弟流 runtime.rs 半成品（未合并态在制品）阻塞，全检查走定向 `-p` 形。
**下一步** 刀⑤c dynamic-import 元素政策穿参（三层签名，req.attr 64F + top.http-rp 8F）→ 刀① violation 事件 → ② 重定向 CSP 复核 → ④ preflight 3xx；mixed-content gen（380 文件 2,264 子测试，端点 shim 已落待导入）与 xhr/cookies/websockets 余量；DC-3 全量对账（验收 ≥38,562）。

[执行契约](../wptfyi-network.md) · [95% 冲刺计划](../../compat/wptfyi-95-plan.md)

| 里程碑 | 状态 | 缺口与证据 |
|---|---|---|
| DC-1 基线与试跑 | ✅ 2026-12-10 | 三通道试跑 + 夹具五维对照落证；固定 revision/commit/执行路径/按路径差额归档 [evidence/2026-12-10-dc1-baseline-trial.md](evidence/2026-12-10-dc1-baseline-trial.md)（本地 evidence，不入库；长期结论在此） |
| DC-2 按簇收敛 | 进行中 | 分片一 ✅（gen 端点族 shim + 记账完整性 + 页锚保真，T9 14P/10F 真面）；分片二首刀 ✅（referrer gen 语料导入 11 目录 1,001 页 + 协议解码 + Referer 刀链登记，**通道接线挂刀⑤⑥① 后**）；分片序：引擎刀⑤→①→② → referrer gen 接线 → mixed-content gen → CSP 未导入目录 → mimesniff 引擎面 → xhr/cookies/websockets 余量 |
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
