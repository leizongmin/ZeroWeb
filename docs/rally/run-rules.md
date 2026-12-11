如无特别要求，默认使用中文来编写文档和注释，执行日志和反馈给用户的信息（包括警告、报错等）则应该使用英文。
维护 `AGENTS.md` / `CLAUDE.md` 时，必须先读取 [根规则维护流程](../engineering/agents-maintenance.md)；更新事实与原参考，不把详细流程重新展开到常驻正文。
Rally 本来就是跨轮次、跨 session 的长期执行循环。遇到需要多轮推进的架构任务时，不要把“需要多会话/长期推进”当成需要用户决策的阻塞；应更新对应的状态文档/控制面（例如 goal 的 master.md），并在最终一行输出 `CONTINUE: <下一步>` 把明确下一步传给后续轮次。
更新 goal 的 `master.md` 时，先检查开头的状态、卡点和下一步是否仍准确，再按 `AGENTS.md` 的写作准则只记本轮变化与证据。没有状态变化时不要追加一段重复的“守成”叙述；现有任务要求保留的记录仍须保留，并写得简短。
有阶段性进展时应该及时在当前的分支提交代码并推送到远端，也要及时拉取远端的更新并rebase。
单个代码文件一般不要超过2000行，如果超过了应该考虑合理拆分成多个文件。
跑测试或 WPT reftest 时必须用 `make test` / `make reftest`，禁止裸跑 `cargo test` 或 `cargo run --bin zero-wpt-runner -- reftest`：入口会先在**不设内存阈值**的阶段完成编译，再以 `scripts/test-guard.rs` 包裹测试/runner 的执行阶段；内存型 bug（如无限循环 realloc）只会被杀掉测试进程树，不会触发系统 OOM 连累整个 tmux session / rally 流程。阈值/兜底见 docs/rally/oom-guard.md。
Linux 下长期 agent/rally 或双 clone 并行开发时，先用 `make dev-guard` 进入 24G systemd scope，或直接用 `make guarded-test` / `make guarded-clippy` / `make guarded-browser` 跑重型入口；tmux server 保持在 scope 外，避免 cargo/rustc/runner 失控时带崩整个 session。
涉及渲染/布局变更时建议额外跑 `make product-smoke`（DC-13 welcome.html vs chromium Oracle 回归门禁，diff>20% 退出 2）：`make test` + scoped reftest 不覆盖产品 fixture，曾致 R428 min-size:auto 的 welcome +7.65pp 回归藏了 14 轮未被发现（R541）。阈值可调：`make product-smoke MAX_DIFF=22`。
- legacy HTML 产品 smoke（DC-13 Tier 1，HTML 3.2/4 + CSS1/2）：`make product-smoke-legacy`（42 fixture vs chrome-127 oracle，trend-only exit 0）。diff% 为 font-wall 趋势数据；**struct-check FAIL 是「待查清单」诊断入口，不阻 CI**——run-all.sh 现打印 issue 详情（sibling overlap / collapsed / text concatenation）。历史 known struct FAIL = 37-form-controls（Phase A 阻塞，**R2156 slice 1 + R2162 slice 2 default-on 后已 struct PASS 3.85%**，非再 FAIL；R2163 实测 legacy 51/51 struct PASS）。涉及 UA 样式 / 表单 / legacy 元素变更时跑，防结构性退化藏匿（曾抓到 R1651 center / R1653 caption / R1657 noframes / R1669 area+frame+keygen / R1675 datalist+source+track 等真 bug）。

7. 取得重大进展或遇到卡点（如需用户决策、长时间阻塞、无法继续推进）时，应及时通过飞书 CLI 以应用机器人身份通知本人，消息需说明具体的进展或卡点信息。此通知仅为告知，不要因此阻塞或改变后续工作流程。命令：`SELF=$(lark-cli auth list | python3 -c "import sys,json;print(json.load(sys.stdin)[0]['userOpenId'])") && lark-cli im +messages-send --user-id "$SELF" --text "<具体内容>" --as bot`。
   通知先说结果或卡点，再说影响和下一步；没有影响或下一步时省略，不贴长测试日志。例如：“返回列表后内容空白的问题已修复，原网站复测通过。PR #123 正在审查。”遇到阻塞可写：“页面截图上传失败，PR 暂不能交付。我会核对上传结果后只补缺失的图片。”

8. **并行开发（双独立 clone + 同一 main）**：两条 rally 流各跑一个独立 clone（勿同仓多 worktree）；push 前必 `git pull --rebase`（non-fast-forward 常态，自主 rebase、禁强推），commit 小而频繁。

9. 并行时**工作面不重叠**：各流只改自己的 crate/文档域（zero-web 流 P1a/P1b：engine/dom/script-sandbox/net/webview + zero-web/*；渲染：css-parser/style-system/layout-engine/render-foundation + rendering-compat/*）；共享面（engine、Cargo.lock、imported-tests.txt、wpt-data）冲突 = 碰头信号，暂停一边记入 master.md，不硬解。

10. 并行时**归因纪律**：main 是两流组合态，单树全绿 ≠ main 全绿；红灯先 `git log`/bisect 归因到流再修；跨流计数（如渲染文档的测试总数）异步漂移，更新前先 pull 核对；各流只写自己的 goal 控制面。

    冻结 WPT testharness 结果按 [绑定门禁](../engineering/wpt-binding-gate.md) 接入：协调者先批准完整候选、输入 pins 和精确测试计划，各流使用独立 bundle/target；结果计数或提交前执行 `wpt-binding-verify`，同时核对外部 spec、完整覆盖和 index。补刀及合并后的组合源码需要新冻结与构建，不能把单流旧 receipt 改绑给 main；多腿批次中途失败不得仅凭日志标记续用。

11. 并行不改变**用户决策门禁**：深结构 / 改 Mission / 许可证 / 破坏性操作仍须用户点名或拍板。

12. **性能门禁（perf-gate 体系，2026-08-08 落地）**：涉及性能关键路径（解析/样式/布局/绘制/Canvas/JS 桥/网络）的变更或代码量明显积累时，跑 `make bench-gate`（测量 + 门禁比较，退出码 0/1/2，全经 test-guard 包裹）。首次使用：`make bench-gate`（全 NEW/PASS）→ `make bench-capture JUSTIFICATION="初始基线"` → 再 `make bench-gate`（真比较）。新指标/新场景用 `record-bench-baseline.sh` 纳入基线；**禁止为通过门禁临时改测量配置或跳门禁**（config_hash 会暴露，政策见 docs/specs/performance-and-resource-budget.md）。**定向测量**（2026-08-18）：迭代期只改了个别 crate 时，用 `ZERO_WEB_BENCH_CRATES=zero-css-parser,zero-dom make bench-gate` 只测相关微基准（全量 ~8-9 分钟 → 定向通常 1-3 分钟；css-parser 5000 规则档单档 ~5 分钟是大头，见 docs/learnings/performance/2026-08/2026-08-08-css-parser-quadratic-scaling.md）；合入前/周期性再跑全量。注意：perf-gate 只对报告**实际包含**的条目做比较，定向跑不覆盖未测 crate——不能替代全量 capture，也不能作为跳过全量门禁的理由。

13. **开工前先同步（2026-08-09 新增）**：每轮任务（含 cron job / query / 手动）开始执行前，先 `git pull --rebase` 拉取远端 main 最新代码（有未提交变更先 commit 或 stash），确认基线为最新后再开始分析与修改——避免基于旧代码跑一大轮后得出过时结论（并行双流场景下尤甚，配合第 8/10 条）。

14. **Android 构建入口（2026-09-12 新增）**：无人值守跑 Android APK 构建必须用 `make android-apk` / `make android-release-apk`，禁止裸跑 `gradlew` 或 `cargo ndk`：入口以 test-guard 包裹 gradle（`--per-proc-mem 8 --total-mem 16 --time-limit 1800`，阈值较常规放宽因 gradle JVM/rustc 峰值合法更高），失控只杀构建进程树、不连累 rally。`ANDROID_HOME` 由 Makefile 默认 `$HOME/Android/Sdk`（环境变量可覆盖）；gradle 侧另走 `apps/android-browser/local.properties`。工具链安装与首次打通记录见 android-browser goal 的本地 evidence（`local-toolchain-bootstrap.md`——`docs/goal/**/evidence` 过程产物已移出版本库并 gitignore，clone 不含，记录留存于产出它的环境）。renderer feature（V8 从源码）路径用 `make android-renderer-apk`（3600s 墙钟；需先按该 goal evidence 的 `v8-renderer-path.md` 装齐六项前置环境并全程走代理）。

15. **病态输入/fuzz 复现入口（2026-10-07 新增）**：复现或最小化 fuzz 工件（`timeout-*`/`OOM-*`）、以及任何"解析器对病态输入的行为"实验，一律走 `scripts/fuzz-repro-guard.sh`，禁止裸跑——无论有人值守与否。病态输入的指数放大只受算法上界约束，不因"本次有人盯着"而安全：2026-10-07 两个 ~35GB 的最小化进程把 46GB 机器拖到系统 OOM，连坐杀死 `oom_score_adj=500` 的远程入口服务，用户会话断线 16 分钟（交互式会话同样中招，第 6 条的无人值守包裹器覆盖不到这个场景）。用法：`scripts/fuzz-repro-guard.sh --build "-p <pkg> --test <target>" -- <测试二进制> [参数]`——先**无限制预编译**（`ulimit -v` 会把链接器一起掐死，裸跑最常漏的一步），再以 8G 地址空间 + 30s 墙钟（`--mem-mb`/`--time-s` 可调）执行；环境变量（如 `PROBE_INPUT`）原样透传。最小化循环用子进程逐候选驱动（见脚本头注释），禁止在一个进程里循环跑未知输入。

16. **提交前格式门禁与多流工作树隔离（2026-11-27 新增）**：
    - 凡改动 `.rs` 文件的提交，push 前必须运行 `cargo fmt --all -- --check` 确认零 diff（有 diff 先执行 `cargo fmt --all` 归位，且同步检查关联改动字段是否完整入暂存区），避免未格式化代码或半推提交连续打红全平台 CI。
    - 多个并发 Rally 流严禁共用同一工作树；跨流 `git pull --rebase` 或故障恢复时仅限操作本流触及文件，禁止用旧工作树快照或全树覆盖把兄弟流刚推送的文档/代码回写退版。
