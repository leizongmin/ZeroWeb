# Fetch 与网络安全策略控制面

**2026-12-10 · Active**。DC-1 已落账（17 目录账面 6,005/45,017；目标净增 ≥33,000，验收 ≥38,562）。DC-2 分片一落地（gen 端点族 shim 14 端点 1:1 + worker 形态按名排除 + 页锚保真，CSP gen 真面 2P/22F→14P/10F）。分片二刀⑤+刀③ 落地（15:04 release，T15–T18 终验）：⑤ Referer 发射＝JS shim `_zwDocReferrerPolicy`（文档 meta 政策解析含传统关键词归一）+ fetch/XHR sync 双臂消费 + img/script 元素 referrerpolicy init + runner 车道 sidecar meta 注入/script·image 臂 `compute_module_referer` 预算 + gen image 臂 PNG 容器 + img 固有尺寸回落/load 派发 task 化/canvas origin-clean（req.attr 面 F2P=64 零回归）；③ cookie jar＝runner 案级 `CookieStore` 包装（credentials=include 逐跳投递）+ zero-net RFC 6265 三修复（is_expired 同秒过期 `>=`、add() 同 key 过期写＝删除 §5.3 step 11、creation-time 继承 step 3，3 常驻测试随规范语义同提交更新）+ pipe 头 append 旗标切分修复（`,True` cookie 值污染根因）＋转义感知切分硬化（e581b5f3d：上游 PipeTokenizer 1:1——`\,`/`\(\)` 语料保真，cors-expose-star/integrity-policy 五文件普查面；修复前后 cors 输出逐字节一致、websockets 211 案 741P/0F 复跑持平；380P/17F 之外另有 T 桶 1＝xhr/send-conditional-cors Timeout，不入 F 账）。四电池：net-api cors 377P/20F→**380P/17F**（cookie 案全清）、redirect 592P→**594P**、http-cache 逐位持平、referrer 全通道共有案 **+64P/−64F P2F=0**、CSP gen 样本 14P/10F 逐位持平。
**卡点** 刀⑤残面（referrer gen req.attr 158F）：img-tag 94F（origin 44/stripped 30/omitted 20——runner image 臂 `compute_module_referer` 只读文档政策未消费**元素 referrerpolicy 属性**，shim face A 与 runner 臂政策输入待对齐）+ script-tag-dynamic-import 64F（origin 44/omitted 20——动态导入通道政策/Referer 缺口，`secfeat_script_arm` referer 参数已接但残面待勘根）。后续刀序：① CSP blocked 臂 violation 事件缺失（T9 6F；T5 面 136F 同源）；② 重定向链 CSP 复核缺席（swap-origin 4F）；④ preflight 后 3xx 未 reject（T1 5F）；⑥ Referrer-Policy 投递四面（meta/sidecar 元注入已落/attr/rel-noref）与 ⑦ iframe/srcdoc 上下文挂 ⑤ 后。workspace 级门禁被兄弟流 runtime.rs 半成品（未合并态在制品）阻塞，全检查走定向 `-p` 形。
**下一步** 刀⑤残面勘根收尾：img-tag 臂元素属性政策注入（image arm 政策输入 = 元素 referrerpolicy > 文档 meta，与 shim face A 对齐）→ dynamic-import 通道勘根 → referrer gen 通道全接线复跑定量；随后刀① violation 事件 → ② 重定向 CSP 复核 → ④ preflight 3xx；mixed-content gen（380 文件 2,264 子测试，端点 shim 已落待导入）与 xhr/cookies/websockets 余量。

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
