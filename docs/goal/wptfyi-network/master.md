# Fetch 与网络安全策略控制面

**2026-12-10 · Active**。DC-1 基线与试跑落地：17 目录账面 6,005/45,017（2026-12-08 快照；立项基线 5,562/44,598），目标净增 ≥33,000（验收 ≥38,562）。固定语料 pin `315976933` 三通道试跑完成（net-api/csp/mixed-content），夹具五维（多源/HTTPS/重定向/动态响应/跨源预检）各有真实网络结果对照。
**卡点** gen 生成簇（referrer-policy/gen 7,378 + CSP gen 2,480 + mixed-content/gen 2,264 + UIR gen 974 ≈ 13.1k 子测试）通过前提 = `/common/security-features/subresource/*.py` 端点族 shim（announce→test→assert stash 三段式），py 路由注册表（97 臂）同框架新增注册面未落。
**下一步** DC-2 分片一：gen 端点族 shim 落地（xhr.py stash 端点 + script.py/document.py 起步），CSP gen/top.meta 样本从 0 pass 起判；随后 referrer-policy/gen 语料导入（fetch-wpt-referrer-policy 拉取 + 通道扩面）。

[执行契约](../wptfyi-network.md) · [95% 冲刺计划](../../compat/wptfyi-95-plan.md)

| 里程碑 | 状态 | 缺口与证据 |
|---|---|---|
| DC-1 基线与试跑 | ✅ 2026-12-10 | 三通道试跑 + 夹具五维对照落证；固定 revision/commit/执行路径/按路径差额归档 [evidence/2026-12-10-dc1-baseline-trial.md](evidence/2026-12-10-dc1-baseline-trial.md)（本地 evidence，不入库；长期结论在此） |
| DC-2 按簇收敛 | 进行中 | 分片序：gen 端点族 → referrer gen → mixed-content gen → CSP 未导入目录 → mimesniff 引擎面 → xhr/cookies/websockets 余量；试跑已见净增抓手 = preflight-redirect 5F（preflight 后重定向应 reject）、cors-cookies 凭据链 |
| DC-3 全量对账 | 待执行 | 验收线 ≥38,562 项通过；weekly coverage 快照对账 |

试跑计数（2026-12-10，pin `315976933`，ZW `228828199`，release `9e63bcf35885d589`）：

- net-api cors 样本：37 案 377P/22F（预检面 166 子测试 161P/5F，5F = preflight 后 3xx 重定向未 reject；拒绝臂 cors-preflight-star 全过）
- net-api redirect 样本：39 案 592P/32F；http-cache 样本：13 案 124P/14F（stash 动态响应面工作；206/PATCH 缓存语义归 47 号 http-cache）
- net-api websockets 全通道：211 案 741P/0F（wss 变体 360 子测试全过 = 内嵌 TLS 端点真实通道）
- csp script-src 样本：126 案 172P/433F/24T（violation 事件语义 136F = DC-2 引擎刀面；effectiveDirective 错配实证）
- csp gen/top.meta/script-src-self 样本：26 案 30P/201F/3T——helper 落盘后 gen 页完整执行可入账（CI 同面 0 pass 为 helper 缺失形态）；通过前提 = `/common/security-features/subresource/*.py` 端点族 shim（协议蓝图已解码，落 evidence 档）+ CSP blocked 臂 violation 事件引擎刀；30P 为 worker/worklet 形态页平凡通过（记账完整性注记：DC-2 扩 skip 或实现 worker 管道）
- mixed-content 全通道：2 案 0P（通道近零贡献，主增量在 gen/ 380 文件 2,264 子测试，同 gen 端点族前置）
- referrer-policy 通道基线：37 案 1P/31F/9T（generic 判据 helper 链缺口；gen/ 7,378 未导入）

碰撞记录暂无。遇到共享写面时，记下对应 goal、文件、归属和可继续的独立切片。
