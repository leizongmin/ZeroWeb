# Fetch 与网络安全策略控制面

**2026-12-10 · Active**。DC-1 已落账（17 目录账面 6,005/45,017；目标净增 ≥33,000，验收 ≥38,562）。DC-2 分片一落地：gen 端点族 shim（`common/security-features/subresource/*.py` 14 端点，respond() 三段式 1:1）+ gen 页 worker 形态按名排除（记账完整性）+ gen 页锚保真（`.https`→:8444、`.http`→http:8000）。CSP gen/top.meta/script-src-self 真实行为面 2P/22F → 14P/10F（T9；伪过 30P 形态清除，案数 26→2）。
**卡点** 引擎刀序（账面增量序）：⑤ Referer 发射补面 + document.referrer（默认策略 SGO；referrer gen ~12k 子测试前置——三 expectation resolver 全含 undefined，⑤落前接线=undefined 面伪过，语料已导入不接线。**勘误 12:38**：初版「engine/net 无 Referer 无 referrer policy 无 document.referrer」系 grep 只覆盖 `.rs` 的漏判——机制主体在 `js_dom_shim` JS 层：`_zwReferrerPolicyOut`（fetch 初始+redirect 逐跳+sendBeacon 通道）、Request referrerPolicy 枚举、`referrerpolicy` 反射属性、iframe 子文档 `_zwReferrer` 均已在 HEAD；真缺口=文档 meta 解析/元素加载面/sidecar 头投递/`__zw_fetch` wire referrer 参数 Rust 侧未读）；① CSP blocked 臂 violation 事件缺失（T9 6F；T5 面 136F 同源）；② 重定向链 CSP 复核缺席（swap-origin 4F）；③ cookie jar 不随 CORS 凭据请求（T1/T2）；④ preflight 后 3xx 未 reject（T1 5F）。⑥ Referrer-Policy 投递四面（meta/sidecar 元注入/attr/rel-noref）与 ⑦ iframe/srcdoc 上下文挂 ⑤ 后。
**下一步** 引擎刀⑤收尾面：文档 meta 解析与元素加载面 Referer 发射（默认 strict-origin-when-cross-origin：同源全 URL/跨源 origin-only）+ `__zw_fetch` wire referrer 参数接线——回归判据用已导入 referrer gen 语料定向页（top.http-rp no-referrer fetch 等 omitted 面转真实 fail-before/pass-after，接线后实测准定量）；随后刀① violation 事件；referrer gen 通道接线挂 ⑤+⑥① 两面。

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
