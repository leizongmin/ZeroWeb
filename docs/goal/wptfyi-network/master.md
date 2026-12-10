# Fetch 与网络安全策略控制面

**2026-12-10 · Active**。DC-1 已落账（17 目录账面 6,005/45,017；目标净增 ≥33,000，验收 ≥38,562）。DC-2 分片一落地：gen 端点族 shim（`common/security-features/subresource/*.py` 14 端点，respond() 三段式 1:1）+ gen 页 worker 形态按名排除（记账完整性）+ gen 页锚保真（`.https`→:8444、`.http`→http:8000）。CSP gen/top.meta/script-src-self 真实行为面 2P/22F → 14P/10F（T9；伪过 30P 形态清除，案数 26→2）。
**卡点** 引擎刀三面（T9 遗留 10F 全部落此）：① CSP blocked 臂 violation 事件缺失（6F；T5 面同源 136F）；② 重定向链 CSP 复核缺席（swap-origin 4F，script/fetch 通道逐 URL 检查点）；③ cookie jar 不随 CORS 凭据请求（T1/T2 登记）。gen 簇放量（referrer gen 7,378 + mixed gen 2,264 + UIR gen 974）挂语料导入与上述刀位。
**下一步** DC-2 分片二：referrer-policy/gen 语料导入（fetch-wpt-referrer-policy 拉 gen 目录 + 通道扩面 + gen 页锚/skip 规则同形扩谓词）；随后 mixed-content/gen；引擎刀按 ①→② 序落。

[执行契约](../wptfyi-network.md) · [95% 冲刺计划](../../compat/wptfyi-95-plan.md)

| 里程碑 | 状态 | 缺口与证据 |
|---|---|---|
| DC-1 基线与试跑 | ✅ 2026-12-10 | 三通道试跑 + 夹具五维对照落证；固定 revision/commit/执行路径/按路径差额归档 [evidence/2026-12-10-dc1-baseline-trial.md](evidence/2026-12-10-dc1-baseline-trial.md)（本地 evidence，不入库；长期结论在此） |
| DC-2 按簇收敛 | 进行中 | 分片一 ✅（gen 端点族 shim + 记账完整性 + 页锚保真，T9 14P/10F 真面）；分片序：referrer gen → mixed-content gen → CSP 未导入目录 → mimesniff 引擎面 → xhr/cookies/websockets 余量；引擎刀序 ①violation 事件 ②重定向链 CSP 复核 ③CORS cookie jar |
| DC-3 全量对账 | 待执行 | 验收线 ≥38,562 项通过；weekly coverage 快照对账 |

试跑计数（2026-12-10，pin `315976933`）：

- net-api cors 样本：37 案 377P/22F（预检面 166 子测试 161P/5F，5F = preflight 后 3xx 重定向未 reject；拒绝臂 cors-preflight-star 全过）〔ZW `228828199` / release `9e63bcf35885d589`〕
- net-api redirect 样本：39 案 592P/32F；http-cache 样本：13 案 124P/14F（stash 动态响应面工作；206/PATCH 缓存语义归 47 号 http-cache）
- net-api websockets 全通道：211 案 741P/0F（wss 变体 360 子测试全过 = 内嵌 TLS 端点真实通道）
- csp script-src 样本：126 案 172P/433F/24T（violation 事件语义 136F = DC-2 引擎刀面；effectiveDirective 错配实证）〔shim 前〕
- csp gen/top.meta/script-src-self：shim 前 26 案 30P/201F/3T（30P 为 worker 形态平凡通过）；**shim 后（T9）2 案 14P/10F**——allowed 臂判据+violation 空数组全过、blocked 臂 take 判据过而 violation 6F、swap-origin 重定向链 4F〔ZW 本轮 / release `39922cdc67829901`〕
- mixed-content 全通道：2 案 0P（通道近零贡献，主增量在 gen/ 380 文件 2,264 子测试，gen 端点族 shim 已落，待导入）
- referrer-policy 通道基线：37 案 1P/31F/9T（generic 判据 helper 链缺口；gen/ 7,378 未导入）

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
