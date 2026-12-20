---
name: zeroweb-guidelines
description: 从 docs/learnings 提炼 ZeroWeb 工程不变式。在本仓编写、审查或重构样式、布局、字体、渲染、IPC、存储及测试代码，排查性能与兼容性问题，或跨 git worktree 共享构建产物时使用。
---

# ZeroWeb 工程方法论

本 skill 是 `docs/learnings/` 踩坑记录的**方法论蒸馏层**：只收录被多篇独立记录印证的跨条目不变式，不重复单条记录的细节。需要某条规则的原始证据/细节时，按子系统到 [INDEX.md](../../../docs/learnings/INDEX.md)（脚本生成，勿手改）检索原文。

## 使用方式与持久性

- 触发后整个编码任务期间持续生效，不因多轮对话或任务切换遗忘；仅当用户明确说「跳过准则」时暂停，恢复编码后自动重新生效。
- 动代码前按改动选择主题，CR 时对照触碰到的条目；先核对适用条件，不把局部经验扩展为无条件禁令。
- **权衡**：这些不变式倾向谨慎而非速度。小改动不必全量过 48 条，自行判断。
- 本 skill 是领域层，叠加在 AGENTS.md 编码准则 / `lei-code-guidelines`（行为层）之上，不复述其行为规则。

| 改动入口 | 必读条目 |
|---|---|
| CSS parser / shorthand | #1–2、#10、#21、#41、#43；触碰热路径加 #23 |
| 字体 / shaping / 缓存 | #3–5、#8；性能改动加 #11 |
| 绘制 / 合成 / 帧复用 | #6–8、#12–14、#17、#36 |
| 布局 / 后处理 pass | #18、#29、#34、#36 |
| IPC / 同步脚本 / 宿主桥 | #12–15、#24–25、#30、#32、#40、#45–48 |
| 存储 / 并发缓存 | #16、#19、#22、#38 |
| 性能 / 测试工具 | #9–11、#17–20、#23、#27–28、#31、#33、#35、#37、#39、#42、#44；shim 循环加 #26 |

## 与「简单至上」的关系

ZeroWeb 中一切来自网页的输入（HTML/CSS/JS 传值）都是**不可信输入**。#1/#2（解析拒绝）、#21（外部尺寸封顶）属于 AGENTS.md「不可简化」清单中的信任边界校验，#16/#31 属于防数据丢失——不得以「简单至上」「不为不可能场景写错误处理」为由放宽这三类。

## 让步边界

以下场景可临时放宽（合入 main 前必须恢复，放宽结束自动恢复全部）：

- 原型 / spike：#7 像素等价、#11 性能三件套、#23 定向性能门禁、#26 trap 域成本模型、#27 产物目录隔离、#28 执行体证据核验、#29 pass 归因与臂覆盖审计、#33 双侧影响预核对、#34 Path B 信号镜像臂、#35 归因采样协议、#36 代理判据阈值校准与多门成对改、#37 切片伪影与真债判别、#39 判读恰集化可先单跑看方向、#41 通道探查与挂点核对可先单跑看方向、#42 期望形折叠通道探查与期望形分类可先单跑看方向、#43 域普查与分域门可先单域看方向（合入前全谱双域跑）、#44 双腿同 profile 与死态排除可先单跑看方向（收账前双腿对齐复跑定谳）、#48 崩溃形勘形分拣可先单跑看方向（接线/钉测半区默认生效），合入前补全验证
- 紧急热修复且用户确认：#11 可先单跑，事后补同条件配对对照

任何场景下不可放宽：#1、#2、#16、#21、#31（信任边界与数据丢失）。

## 维护

每日 rally cronjob 按 [docs/rally/learning-maintenance.md](../../../docs/rally/learning-maintenance.md) 自动维护。
修改适用边界后对照 [评估样例](evals/evals.json) 检查决策；离线核对不等于真实 Agent 行为评测通过。

## 一、解析与语法边界

### 1. 共享值 parser 总比消费方 grammar 宽

解析 CSS 值时，通用 parser（长度、颜色）接受的范围总是比具体属性的 grammar 宽。跨属性/shorthand 边界后，必须按**消费方 grammar** 再收紧：未知 token 必须整体拒绝而非静默忽略，重复组件按 grammar 判定（`text-decoration-line` 允许重复、颜色不允许），delimiter 数量与空段必须校验，跨 longhand 的 shorthand（`place-*`）要逐侧验证。

### 2. keyword 匹配必须验证 token 边界

裸 `starts_with(keyword)` 会把更长的 ident 拆成「关键字 + 剩余」，非法语法因此被接受。匹配 keyword 后必须确认后续是 token 边界；分段语法局部成功后不得忽略尾部输入。

## 二、字体与文本

### 3. 跨子系统的度量/advance/metadata 必须单一 owner

layout、paint、raster 各自维护同一度量的副本必然分叉。任何改变 used font size/度量的功能，必须同时核对 shaping size、layout fragment width、paint consumed advance、raster size 四处；度量路径与 shaping 路径必须同源（以 hmtx 精确值为准，hinting 取整会在逐字符累计后变成可见误差）。

### 4. fallback face 必须独立解析自己的 descriptor

FontLoader 只解析 primary face 的 feature descriptor 会让 secondary face 用错 descriptor；不同 face 的 descriptor/size-adjust/unicode-range 会产生不同 glyph 序列，必须进入对应 face 的决策与 cache key。

### 5. 缓存键必须等于构造函数的真实输入

键过宽 → 缓存不生效；键缺输入 → 静默错误结果。缓存键必须覆盖全部影响输出的元数据（face descriptor、fallback chain、axes），并按真实消费层次分组（如「字体链+字号 → 字符」两级结构）。

## 三、渲染与双路径

### 6. 双实现路径必须有共享等价断言

CPU/GPU、headless/native、JS-shim/native-DOM 每多一对双路径，就多一个静默分叉面。测试若只验证两条线的交集（CPU 软件渲染正确 + GPU 无头单图元正确），用户实际走的路径（GPU 窗口 + 合成器多进程）仍可能是错的。渲染路径必须有像素等价断言；DOM/API 路径比较可观察状态与事件。视觉和行为分别验证，截图不能替代语义断言。

### 7. 「复用上一帧像素」类优化必须先过像素等价测试

blit、脏矩形、缓存帧优化会改变混合操作序列；半透明混合不满足结合律，「看起来一样」不算数。必须与全量渲染做逐像素等价对比再合入。

### 8. 数据结构变更必须同步全链路转换点

新增字段不会自动穿过显式转换边界（`TextFragment` → `InlineLayoutFragment` → `PaintFragment` → stored path）。加字段时必须审计所有转换路径，只测单一入口会让其他路径静默丢字段。

## 四、性能

### 9. 稳定策略开关禁止进热路径，在边界快照传递

进程/pass 内稳定的开关（环境变量、配置）不允许出现在逐节点、逐 run、逐 glyph 循环里。在公开入口读一次，把值传进递归 helper；或用进程级快照机制。本项目已因此消掉多个 >3% 的 `getenv` 热点。

### 10. 逐 token/节点循环禁止从输入头重扫

循环内任何 `char_indices().nth(pos)`、全树 collect、每 IFC 全文档扫描都会把 O(n) 放大成 O(n²)；昂贵子树扫描应先判断有无消费方，无消费方直接跳过；大对象穿越递归优先借用（`Box`/`Cow`）或 `Arc` 共享，不做深拷贝。

### 11. 性能验证三件套：同条件配对 + 正反序双跑 + 正确性断言

共享主机有频率漂移，整页单次时间证明不了收益。相关路径做同条件 A/B 正反序对照；微基准按需绑核并记录亲和性，正式 bench-gate 必须保持既有基线的 CPU/可用并行度/配置口径。绑核导致 `available_parallelism()` 或配置变化时记 INCONCLUSIVE，不改报告或基线强行比较。纯渲染优化用 PNG SHA-256 或逐像素验证不变；语义修复核对预期变化及邻近回归，非渲染路径用对应行为断言。

依据：[布局开关配对测量](../../../docs/learnings/performance/2026-08/2026-08-18-snapshot-layout-env-at-pass-boundaries.md)、[绑核与基线不可比](../../../docs/learnings/performance/2026-09/2026-09-13-affinity-available-parallelism-budget-gate.md)。

## 五、多进程与 IPC

### 12. 多进程测试必须用新鲜构建的 peer binaries

独立 bin（zero-renderer、zero-compositor）不在测试包依赖树里，`cargo test -p X` 不会重编它们。spawn 陈旧二进制会产出**稳定的**假绿/假红，症状伪装成代码回归。测试前显式 `cargo build` peer 或用 `CARGO_BIN_EXE` 注入；spawn 查找链要完整（env → CARGO_BIN_EXE → exe 上溯 → PATH）且找不到时显式报错，不静默回退。

### 13. 高频生产-低频消费的全量状态消息用 latest-wins 合并

生产者高频发可替代的完整快照（如 `ViewPainted`）而消费者只能处理有限帧时，逐帧处理会堆积过期工作。确认中间状态无独立副作用后用单槽 latest-wins 消除重复转换；按键、点击、增量变更和事务消息不能按该规则丢弃。

### 14. watchdog 必须同时具备资源终止与降级路径

只更新状态、不终止卡死进程、不切换帧来源，会把一次慢帧放大为永久空白。跨进程链路的超时机制必须同时提供「杀掉无响应进程」和「回退 legacy/可用路径」两个出口；空闲后再产帧的合法场景不能误判超时。

### 15. 消息暂存队列不能同时作为优先输入和回退输出

等待特定响应时把无关消息塞回同一队列，会让循环不再阻塞、单核自旋，目标响应即使到达也读不到。无关消息应进独立局部队列，退出等待后再恢复。

## 六、存储

### 16. 持久化状态必须单一写入者，事务必须统一 latest view

原子 rename 只保证单次替换无半文件，不解决多进程内存副本的 lost update——共享目录 ≠ 共享所有权。跨进程持久化必须确立单一 writer，其他方走 IPC。事务系统内 get/add/put/delete/cursor 必须共享同一套 mutation 可见性判断（latest view），各操作重复实现不完整检查必然分叉。

## 七、测试与验证

### 17. 测试断言必须验证真实行为，警惕 stale 数据假绿

断言「快照序号变化」会被空白首帧满足；断言图元非空会放过格式错误；读对比文件前必须确认它是新鲜产物（orphan stale PNG / 缺资源的 webfont 都会造成假绿或假红）。断言要落在真实 DOM 状态、消费方可解析的内容上。

### 18. 布局诊断必须用实际输出验证，不得纯代码推测

code-trace 只是假设，A/B 零效果时继续猜「大概是字体墙」会指向完全错误的函数。reftest 修复前先 `REFTEST_DEBUG=1 make reftest-oracle` 读 ZW 实际输出的 origin/size/color，再用 probe 确认执行路径。

### 19. 进程级全局资源必须跨模块串行化

Rust test harness 在同进程并行跑用例。持有进程级全局资源（FD 计数、全局单例、持久化设置文件、空闲端口）的测试，必须复用同一把跨模块锁或显式串行；多进程 fixture 动态资源要验证完整闭包再导入。

### 20. 跨平台测试必须显式处理资源差异并先门控能力

字体路径、路径分隔符、端口机制因平台而异，只适配单平台 = 其他平台假失败；跑 GPU/性能基准前先探测能力并与 baseline 的 platform_class/cpu_model 匹配，不匹配标 INCONCLUSIVE，不更新共享 baseline。fixture 路径用 `concat!(env!("CARGO_MANIFEST_DIR"), ...)` 编译期拼接，不依赖进程 cwd。

## 八、数值与资源边界

### 21. 外部可控尺寸先封顶，缓冲区算术用饱和运算

JS 传入的 f32/u32 推导出的尺寸/偏移/半径，使用前必须有界；f32→i32 是饱和而非回绕，饱和到 `i32::MAX` 后的加减必然 overflow panic。像素缓冲区大小恒用 usize 域 + `saturating_mul`/`checked_mul`。所有开 socket 的旁路复用统一资源预算，防止 FD 耗尽。

### 22. 跨线程缓存满足实际 trait 与所有权约束，扩展接口保持既有语义

`Send + Sync` 回调的捕获状态须满足实际包装类型的 trait 与生命周期要求；如 `Arc<Mutex<T>>` 要求 `T: Send`，加锁不会把非 Send 对象变为 Send。优先缓存计算后的值；当前 `Document`/`StyleSystem` 的非线程安全成员不应跨线程捕获，类型是否可传递由编译器和具体字段决定，不能只凭出现 `Cell` 就断言非 Send。已满足约束的线程安全复合类型不受“纯值”限制。向既有算法传入扩展数据时核对原解析语义与新增分支，避免不相关结果改变。

依据：[回调缓存 Document 的编译失败](../../../docs/learnings/patterns/2026-08/2026-08-05-callback-closure-send-sync-no-document.md)；以当前类型定义与编译器约束为准。

### 23. 正确性/合规修复必须过定向性能门禁

必要的 spec 合规/安全修复常在热路径上顺手引入 2–16x 回归，全量周期性门禁要一周后才暴露（canvas stroke mask 16.7x、worker terminate 轮询 8.8x、CSP 源列表 2.1x——三例同模式、不同根因）。触碰 parser/热路径的修复合入前跑定向测量（`ZERO_WEB_BENCH_CRATES=<crate> make bench-gate`）；预计算/缓存优化还要复核同对象其他基准（parse/check 互为约束），检查路径省的钱不能在解析路径输光。

### 24. 页面 JS 同步等待的 IPC 消息处理必须绕开主循环 dispatch

renderer/worker 进程内任何「页面 JS 正在等结果」的新 IPC 消息类型（命令、求值、托管类），处理路径必须挂在 reader 线程路由或独立托管线程上，不得只挂主循环 `dispatch_message`——主循环会被同步 automation/脚本执行长期占住，挂在其上的消息永远轮不到，形成跨进程三方互等死锁（页面 JS 等响应 ↔ 主循环等 JS 执行 ↔ 命令排队），且死锁侧无任何日志，症状是端到端测试 20s 超时。SW 求值下放 renderer 即因此死锁；响应/命令同走 reader 线程旁路是不依赖主循环的正确基线。

### 25. 嵌入宿主桥面必须与页面 runtime 契约逐项对齐

WebView 等嵌入宿主暴露给 JS shim 的能力桥（`__zw_*` callback/hook、contentWindow API 暴露）缺失、上下文错位（client id/referrer/相对 URL 基准不按当前 global 解析）或未按每个脚本执行入口武装（独立 `execute_script` 不触发 begin-script hook）时，页面侧对象停在 stale 状态或 API 缺失——症状伪装成时序/超时问题，等待和加超时只会掩盖缺失的发现通道。新桥面必须对照页面 runtime 契约逐项核对存在性、client 上下文与武装时机（SW registration 发现桥、Cache API iframe 上下文、投影轮询重装三例同模式）；排查时断言要读底层 manager 状态而非页面侧缓存投影。

武装时机必须双向校验：缺武装 → 页面对象 stale（上述三例）；带副作用的武装（状态发布、缓存换代、全量失效）同样不得落在逐调用入口的 hot path——高频入口每次重复注册会反复打断页面异步流，症状是整面 pending/超时而失败形状指向下游。once 武装语义必须旗标化，且各入口（页面脚本常规武装 / 裸调用首次武装 / 沙箱重建复位）的复位时机逐一写明；入口的逐调用尾部副作用（如 pending mutation 应用）与武装语义分开门控，不能一并省略。

依据：[裸 execute_script 逐调用重注册 DOM 桥撞毁 iframe 文档异步物化](../../../docs/learnings/bugs/2026-10/2026-10-31-execute-script-dom-bridge-rearm.md)——与上述三例缺武装同维度、反方向。

### 26. shim 热循环内的属性读必须按 proxy trap 域计成本，循环不变量提出循环外

js_dom_shim 中凡对象可能是 `_makeProxy`/`_wrapHandle` 产物，「属性读」即 get trap + 可能的 host 回调往返（`__zw_*`，µs 级），不是纯内存访问——代码看起来是纯 JS，成本完全不可见，扫描循环随条目累积二次方放大成文件级 Timeout（R350：Range-mutations 五用例 90s 只跑 28%，单操作微基准却全部「便宜」）。写 shim 扫描循环前必须先问：每条目读什么、读几次、读的对象属于哪个域；恒定键（尤其另一对象的键）必须读一次提出循环外（trap 域这是 50x 级差异，非常规微优化）；前置守卫本身含昂贵读（如 parentNode 上行）时改为「便宜键比对命中后才做守卫验证」。

**验证方法陷阱**：单段微基准可能全部「不慢」（缓存/短路掩盖组合效应），需用等价轻量实现整体替换做 A/B 得到总量差（native 11.46ms vs stub 0.10ms），再逐段把原逻辑加回定位。

### 27. 跨 worktree 禁止共享构建产物目录

cargo 的产物身份（package ID / `-C metadata`）不区分 path 依赖在不同 worktree 的源码差异：共享同一 `CARGO_TARGET_DIR` 时，第二棵树编译同名 crate 会把第一棵树的 rmeta/rlib 原地覆盖，而 fingerprint 仍判「fresh」——后续编译静默链接到错误产物。症状（A/B 测出伪值、下游 crate `unresolved` 符号）从不指向污染源。跨树构建必须用独立 `CARGO_TARGET_DIR`；复用共享 target 时，返回主树先对在另一棵树编译过的 crate `cargo clean -p`，不信任增量结果。

依据：[worktree 共享 target 指纹污染致 A/B 伪值](../../../docs/learnings/platform/2026-08/2026-08-18-worktree-shared-target-dir-fingerprint-collision.md)、[共享 CARGO_TARGET_DIR 静默覆盖主树产物](../../../docs/learnings/bugs/2026-10/2026-10-02-shared-cargo-target-worktree-corruption.md)。

### 28. 执行体代码版本必须以最终链接产物内容为证据

Fresh 输出、构建耗时、`deps/` 下 rlib 的字符串检索、对另一个 bin 的 `-p` 构建，都不是「该二进制包含某段代码」的证据：deps/ 下同一 crate 可并存多个 fingerprint 变体，独立 bin target 不在其他包的构建闭包内（修 shim 后 `-p zero-browser` 不会重编实际执行它的 zero-renderer）。探针、A/B、对账等行为验证前，先对将要执行的产物本体核验：`nm <bin> | grep <新符号>`（base 应 0 命中）或 `grep -a -c <特征串> <bin>`；主进程二进制 grep 不到 shim 字符串属链接器 GC 正常现象，核验对象必须是实际执行该代码的进程二进制。反向陷阱同样成立：字面量特征串 0 命中**不构成「未烙入」的反证**——串经运行时折行（注释换行劈开）或 format! 编译期 piece 切分后，源文件与二进制里都不存在连续字节串，strings+grep 恒空。烙入核验优先符号门（新增函数名 b1 符号表可检出、b0 为零，不依赖字面量连续性）；必须用字面量门时，选串先在源文件实测单行连续存在（优先代码标识符与构建期字面量，不用 commit message 措辞），format! 串按占位符逐 piece 拼接；单门假阴性先三角验证（双 bin md5 差分＋符号门＋源码 grep）再定「自拒 vs 毒化」，不据单门弃跑整块电池。

依据：[cargo Fresh 与多 rlib 变体](../../../docs/learnings/bugs/2026-10/2026-10-07-cargo-fresh-multirlib-not-base-evidence.md)、[shim 修复未进 renderer 二进制](../../../docs/learnings/bugs/2026-10/2026-10-07-renderer-shim-not-in-browser-binary.md)、[二进制签名串折行切分——sig 门选串三律](../../../docs/learnings/bugs/2026-11/2026-11-09-binary-sig-string-line-wrap-split.md)、[format! 占位符切分面标记——字面量 FM 门假阴性](../../../docs/learnings/bugs/2026-11/2026-11-22-format-placeholder-splits-face-marker-literal.md)——后两例同结论不同切分机制。

### 29. 布局输出是 pass 叠加态：归因按 pass 粒度 kill-switch，加臂先审计门控覆盖与回填覆盖

布局最终几何是 taffy + 十余个后处理 pass 的叠加态，单看最终渲染值无法归因到机制——推断「某 CSS 语义不存在/已被承担」前，先用 kill-switch 环境变量逐个关闭 pass 定位真实承担者（绿案可能是另一条回填/位移 pass 间接撑住的）。给 pass 加臂或按书写模式门控时，必须同时审计：未门控书写模式（vertical）下同一 CSS 语义由谁接管——本项目 vertical 与水平是两套代码，水平臂修的 bug 在 vertical 侧几乎总有对应缺口；以及后续 pass（凡「把 auto 盒长回内容」的回填）是否会覆盖本臂的写入。

依据：[abspos AR 传递与 R1743 回填覆盖](../../../docs/learnings/bugs/2026-10/2026-10-07-abspos-ar-transferred-size-floors.md)、[vertical 写入模式 AR 传递缺口](../../../docs/learnings/bugs/2026-10/2026-10-07-taffy-ar-transfer-no-content-max-vertical.md)。

### 30. shim 异步多事件接口的事件必须 task 承载，禁止用 microtask 链模拟事件间隔

FileReader、XHR 进度族、IDB request 族、MediaElement 族等多事件异步接口，shim 内事件派发一律走 task 粒度（runner 的确定性 setTimeout FIFO stub 是基座），不得用 `Promise.resolve().then` 链逐事件间隔。平台语义里相邻事件是独立 task，promise 续体（含 WPT promise_test 完成回调）在 task 之间全部 drain，EventWatcher 状态机必然推进到位；microtask 链则把「最后一个事件」与 harness 完成回调排进同一条微任务队列竞速，成败取决于测试写法（`wait_for` 位置、中间 await 跳数），失败形态随用例漂移、无法用确定序解释，极难归因。无 host 环境回落 microtask 仅粒度退化、序不变。依据：[FileReader 事件 task 承载](../../../docs/learnings/platform/2026-10/2026-10-11-wpt-eventwatcher-task-dispatch.md)。

### 31. 不可再生语料资产：工具失败/清理路径禁止删除既有文件，权威源只认 pinned 快照

测试语料（wpt-data 等）的可再生性由 git 跟踪、pinned 快照、manifest 三处台账共同决定，三者皆外的本地案只有一份副本，删除即永久丢失。维护工具（导入/下载/重建目录）的失败与清理路径不得 `rm -f` 或覆盖写「本次产物」——同一目标路径可能正是语料既有案的唯一副本；目标已存在时先备份到资产目录外或拒绝执行，导入后核对分母与逐案结果未漂移。corpus 的权威源是 pinned 快照，live 上游 master 只是补充源：上游持续改名/归并 ref，master 下载的失败率随导入时点推迟必然上升——失败路径被触发是常态而非例外，不能按「罕见分支」降低其安全等级。

依据：[import-wpt ref 404 连带删除既有案](../../../docs/learnings/bugs/2026-10/2026-10-13-import-wpt-master-pinned-mismatch.md)、[空 REF 触发失败路径删文件](../../../docs/learnings/bugs/2026-09/2026-09-12-import-wpt-empty-ref-deletes-test-file.md)、[连锁 fetch-wpt-data 抹掉未入 tag fixture](../../../docs/learnings/bugs/2026-10/2026-10-06-wpt-data-refetch-wipes-untracked-fixtures.md)。

### 32. shim 同一树节点可并存多族稳定 JS 包装：identity 操作先认来源族，写回保持原对象

js_dom_shim 里「同一 DOM 节点 = 同一个 JS 对象」不成立，且多族并存是设计使然：树行走/getElementById/querySelector 返回按 `(sel, handle)` 缓存的 sel-proxy，innerHTML 解析经 named-prop 写入的 `globalThis[id]` 就是活树真实节点对象，文本节点包装逐访问新建——跨族 `===` 恒为 false。涉及节点 identity 的保存/断言路径先确认对象来源族；跨族匹配用「双侧重投影到同一族再比」的 match-only 模式，凡写回端点/容器的值保持调用方路径原对象——重投影对象作写入目标反而丢 identity。`globalThis[id] = node` 型注册的 guard 不能只查 `undefined`：同一文档重复解析是常态，注册值必须自带世代标记并可覆盖刷新，否则上一代死 wrapper 滞留，方法落空、删除断言静默失真。

依据：[js_dom_shim 多族包装 identity 恒败与吸附目标重投影陷阱](../../../docs/learnings/bugs/2026-10/2026-10-14-js-dom-wrapper-family-identity.md)。

### 33. self-source reftest 的判定单位是双侧像素一致，PASS 不证规范符合

corpus 的 test/ref 两页均由本引擎渲染，判定是两页像素差而非单页绝对正确性：双侧同错的自洽 PASS 会长期掩盖共享渲染缺陷（新功能与旧功能在 ref 页混搭时，旧功能缺口以新案形式冒头；probe 时两侧行为差先归因「渲染路径不自洽」，不直接归因 ZW vs chromium）。修共享缺陷前先画两侧预期渲染对照，确认方案下「双侧一致」不变式仍成立——只让 test 侧回退的单侧门控必然失配（ref 侧无该属性、门永不触发，两侧朝相反方向变化），可行方向只有双侧同修到一致或整体回退。

依据：[border-radius 弧带缺失被 corpus 自洽掩盖](../../../docs/learnings/bugs/2026-10/2026-10-18-border-radius-band-sharp-strips.md)、[配对型 reftest 单侧门控无法恢复双侧一致](../../../docs/learnings/bugs/2026-10/2026-10-19-reftest-pair-single-side-gate-futile.md)。

### 34. collect 期 styles 依赖判定必须触发即记录，paint 空 styles 重跑走信号集镜像

layout 与 paint 复用同一 collect 逻辑却是两条通道：存储容器（Path A）持真实 styles，非存储容器 paint 走 Path B 以空 styles 重跑 IFC（R72 裁决，不可改为传真实 styles）。collect/finalize 新增任何 `styles.get(&id)` 依赖分叉，Path B 查表恒空、判定必然塌向固定侧——layout 趟正确、paint 趟劈叉，症状是 `inline_layout` 单测全绿而真实页面绘制错位。正确形态：判定为真**即记录**进 `NodeIdSet`（触发即记录天然覆盖所有门控组合，优于信号侧重扫 DOM），容器收尾存进 `LayoutBox`（store-gate return 之前——Path B 容器恰是非存储容器），分叉改双通道 `styles.get(&id).map(直判).unwrap_or_else(|| 信号集.contains(&id))`，paint 经既有 builder 通道注入同一信号集逐位镜像；嵌套递归 clone 子 ctx 时子层触发 merge-back 回容器 ctx。给该面写断言前先查 store-gate：纯 Ahem 存储路径单测绿不证明 Path B 正确，需另建空 styles + 注入信号的镜像臂断言。

依据：[IFC collect styles 依赖判定的存储信号镜像](../../../docs/learnings/patterns/2026-10/2026-10-23-ifc-collect-styles-dependent-branch-needs-stored-signal.md)——同一失败形态此前已四度独立修复（R4310 vertical_walk_nodes、R4312 block_child_walk_nodes、R5177 color_divergent、R5235 nested_atomic）而规则未成文，本条为第五例成文收敛。

### 35. 归因实验先采样再查档后 bisect，单跑数字不构成归因证据

corpus 单案 mismatch % 与 bench wall-ms 都有运行间/窗间非确定性（HashMap 迭代序/绘制序抖动放大成亚像素 AA 差；CPU 频率窗使微基准跨窗漂移 2–3×），单采样恰好连续命中同档会呈现「确定性」假象，而 bisect 每臂只跑一次，必然把波动钉成无辜代码片——同一轮可先后得出两个相互矛盾的归因结论。归因协议固定三步：先同二进制对目标案连跑 ≥3–4 次，值有波动即判 flake、退出代码实验；再查 goal 文档证据链，漂移案名大概率已归档为已知 flake；仅对采样稳定的案做撤片/stash 实验。「单跑数字」与机制分析矛盾时优先怀疑采样不足，不修补机制解释——门控谓词静态可读，机制矛盾是比数字更硬的证据。「机制无效/必要」判定同域：探针语境证伪证的是「该语境下无效」——机制触发前提未达（短 turn 探针页分配压力不足以驱动 GC）时机制休眠，休眠态零效果不可外推为真页语境无效；贴预算面终裁走 ×N 真时长定界＋终字节构建 ×1 复跑双证，单次截断/完成都在 ±5% 方差带内。

依据：[单案 reftest % 值运行间波动——单采样钉出无辜代码片](../../../docs/learnings/bugs/2026-10/2026-10-25-reftest-single-sample-attribution-flake.md)、[CPU 频率窗效应——bench-gate 跨窗漂移误判归因](../../../docs/learnings/performance/2026-09/2026-09-14-cpu-freq-window-bench-drift.md)、[探针语境证伪 ≠ 真页语境无效——机制休眠态零效果不可外推，贴预算面 ×N＋终字节双证](../../../docs/learnings/performance/2026-12/2026-12-07-probe-context-falsification-and-budget-boundary-variance.md)。

### 36. 几何代理近似结构判据时，阈值按代理量真实变化域校准；同一判据的多个门成对改

paint/layout 常用可测量代理（盒高、inline 高度和）近似不可直读的结构量（行数）做门控判据（box 背景抑制、border 门、fragment 门、selection 行高亮站）。阈值必须按代理量的真实变化域校准，不能只对照直觉尺度：单行 inline 盒高的下界是 computed line-height 解析值与所在 run 的行高最大值（继承与 strut 均生效），不是字号——`content_height > 1.5×fs` 式判据在 `line-height: 4×fs` 的单行盒上必然误判多行，行数不变而行盒高随 line-height 无界增长是这类判据的系统性盲区。代理判据在 paint 层多点独立复制，校准缺口随复制扩散：同一不变量的多个门必须共享同一阈值输入与同一开关成对改，只改一处则互补路径劈叉（抑制侧生效、发射侧照旧）。行高键记在 IFC owner 盒上、流内 inline 自身映射为空，代理输入取自哪个节点必须按通道核实。

依据：[「高度 > 1.5×fs」式多行代理判据会被 line-height 膨胀欺骗](../../../docs/learnings/bugs/2026-10/2026-10-27-line-height-inflation-fools-height-proxy-multiline-gates.md)——同形缺口此前已在 border 门独立修复过一次（R4332），本条为第二次成文收敛。

### 37. 分窗切片语料的挂账行开工前先判伪影与真债，判据是失败窗内断言真的执行过

语料按 `?N-` 窗切片跑批后，两类确定性伪影与真实缺陷的外部签名完全相同（恒红、形状固定、逐代复现）：断言块跨窗界时后窗 variant 跳过 exec、只跑 after-reads 读未执行命令的原树；有状态读面（dps、stylewithcss 等）期望值沿录音会话链逐案泄漏、每窗新开重置回退默认，窗界后首案必然失配。「确定性复红＝非伪影」不成立——伪影同样逐代复现；隔离探针自己执行了命令、状态新开，与失败 variant 是两条时间线，探针绿不能反证语料红是引擎债。开工协议：挂账族逐行核窗界分布（断言序号是否跨界、同形行在别窗或单窗切片是否绿）；疑似伪影用执行证据定谳（variant 门控 DBG、断言序号算术、会话状态机逐案对账吻合），伪影行除名记档不修；控制面挂账数字是开工输入不是验收目标，勘误随轮回写。

依据：[挂账族窗界分布勘误 ×5+×2→×4 真债](../../../docs/learnings/bugs/2026-11/2026-11-07-window-straddle-accounting-audit.md)、[切片伪影决定性证据＝失败窗内 exec 是否运行](../../../docs/learnings/bugs/2026-11/2026-11-06-dbg-probe-read-point-mismatch-harness-assert.md)、[录音会话状态泄漏每窗恰好一处孤立红行](../../../docs/learnings/platform/2026-11/2026-11-06-editing-corpus-recording-session-state-leak.md)——三例独立成文。

### 38. match 判别式禁止创建锁 guard，臂内再锁前先 let 绑定释放临时

`match x.lock().expect(..).foo()` 形态禁止：判别式里创建的 `MutexGuard` 临时存活到**整个 match 表达式结束**——即使返回值是 owned、臂内没有引用 guard，它仍在所有臂执行期间持锁，臂内对同一 `Arc<Mutex<>>` 任何再 `lock()` 都是与自己死锁（`std::sync::Mutex` 不可重入）。失效形态：同步阻塞、无 panic、无 poison，挂死早于任何臂内语句故 `tracing` 不可达，构建与 clippy 全绿（`significant_drop_in_scrutinee` 是 nightly lint，不在门禁），单线程路径首次锁即挂、测试也未必踩中——最隐蔽的死锁形态。规则：判别式里只保留纯表达式，凡调用会创建 guard 的函数一律先 let 绑定再 match（guard 在 let 语句结束即释放）；挂死早于臂内任何语句时优先怀疑判别式临时存活，用 `gdb -p <pid> -ex "thread apply all bt"` 看双锁等待定谳。本条是形态禁令、无验证成本，不属于信任边界/防数据丢失，也不是可在原型阶段放宽的验证类——任何阶段默认生效。依据：[match 判别式临时 MutexGuard 存活整个 match——臂内再锁自死锁](../../../docs/learnings/bugs/2026-11/2026-11-08-match-scrutinee-mutex-guard-deadlock.md)。

### 39. 门禁与 A/B 差分判读必须恰集计数与键清单——存在性形门放行空转，键域漂移与采样截断伪装回归

凡判定批跑/腿/探针「是否跑对」的判读式，必须落在恰集上：`passed == N && N > 0`（N 用 preflight 实测定谳的期望用例数）、失败键恰集清单，判读键保留页名全前缀且与计数同域。存在性形判据只证「有东西通过」，不证「被测面完整执行且是目标面」，三类空溃在门下全部洗白成绿：libtest 对空匹配过滤器恒 EXIT=0（`--exact` 裸名/短前缀 → `0 passed; 3844 filtered out` 假绿，`--exact` 还须落在 `--` 之后）；探针页 include 链缺 `/common/subset-tests.js` 整页空转只剩探针本体 P=1，P>0 门放行刀体零覆盖；FILTER 子串匹配拉入探针页、judge 剥页名后探针键与语料键同形碰撞，误计 P2F/虚增 new-row。恰集门顺带防条目静默漂移：语料条目改名/删除立即使期望数失配红出，而非假绿。

差分对账是同族纪律的假回归方向：A/B Pass 集比较默认两侧键集与采样深度同域，该假设破坏时键差全部记成 REGRESSED——子测名由序列化参与生成时，序列化变更=全语料改名，签名差呈大面积 REG 但逐页 gained/lost 完美配对且 Pass→Fail=0，先配对分解再定谳；页级墙钟截断使两侧到达深度随机不等，「未跑到」记成 REGRESSED，对可疑 REG 页双臂提高 CASE_WALL_S 复跑，SET-IDENTICAL 即窗口伪影，不转抄进收账。

依据：[cargo test --exact 裸名 0P 假绿 EXIT=0](../../../docs/learnings/bugs/2026-11/2026-11-11-cargo-test-exact-needs-full-path.md)、[探针页缺 subset-tests.js 空转假绿](../../../docs/learnings/bugs/2026-11/2026-11-11-probe-missing-subset-tests-include-idle-false-green.md)、[FILTER 子串拉入探针页页键碰撞](../../../docs/learnings/bugs/2026-11/2026-11-11-filter-substring-pulls-probe-page-page-keyed-judge.md)——假绿三例同日独立成文；[typed-om toString 参与子测命名——序列化变更伪装全语料回归](../../../docs/learnings/bugs/2026-11/2026-11-20-typedom-tostring-subtest-rename-masquerade.md)、[CASE_WALL_S 截断窗假回归](../../../docs/learnings/bugs/2026-11/2026-11-20-wpt-case-wall-truncation-fake-regression.md)——假回归两例同日独立成文，两方向同族，构建侧先例见 #12。

### 40. shim 侧落在页面可达 JS 语义机制面上的对象形态必须显式选免疫形——平台对象挂接口原型、收集走免疫形、内部槽不可枚举

js_dom_shim 暴露给页面 JS 的全局平台对象（navigator/location/history/storage 家族及后续新增接口）一律 `Object.create(<Interface>.prototype)` 构造，不得只建值平面对象：平面对象的原型链直通 `Object.prototype`，页面 SDK 的原型定向写（从根对象沿 `.p` 行走 s 步存 canary 的混淆 opcode 是实测形态）会落成 `Object.prototype` 可枚举数据属性，污染面是**所有**页面对象——页面代码对继承键的 `for-in` 消费在远处爆 TypeError，又被页面自身 try/catch 静默吞掉，写入点与爆点跨脚本分离，症状（cookie 链断、SDK init 停摆、feed 满窗空）无法从现场回溯到落点。标准面三件套：接口对象（无 [Constructor] 时 `throw new TypeError("Illegal constructor")`）、`Symbol.toStringTag` 品牌注记（w/e 缺省 false 与 WebIDL 形一致）、实例经 `Object.create(接口原型)`；判别读数 `Object.prototype.toString.call(obj)` 须报 `[object Navigator]` 类品牌而非 `[object Object]`。反向同理：实现侧自身的状态载体同样被这些公开机制扫中——收集用户提供可迭代值禁止逐个写入新建 JS 可见数组（`push`/`arr[len] = v` 走 `[[Set]]` 沿原型链，页内毒化的 `Array.prototype['N']` getter-only accessor 使严格模式写入必然 TypeError），改用数组字面量一次成形（CreateDataProperty 不走原型链）、`Object.defineProperty` 写索引或字符串拼接免疫形；实现实例的内部槽一律 `Object.defineProperty(…, enumerable: false)`——可枚举内部槽会进 support 判官的 for-in 比较集，把逐分量 epsilon 比较退化成 identity/数组比较（内容相同恒假红、`−0`/`NaN` 语义差异显形）。本条是页面/判官可达语义面的形制约束、无验证成本，不属于信任边界/防数据丢失，也不是可在原型阶段放宽的验证类——任何阶段默认生效。

依据：[平面对象 navigator 被原型定向写污染 Object.prototype](../../../docs/learnings/bugs/2026-11/2026-11-13-navigator-interface-prototype-absorbs-proto-writes.md)；[shim sequence 收集×中间数组×毒化原型索引 accessor＝严格模式 TypeError](../../../docs/learnings/bugs/2026-12/2026-12-04-shim-sequence-collect-intermediate-array-proto-poison.md)、[实现侧可枚举内部槽进 support 判官枚举＝全局假红面](../../../docs/learnings/bugs/2026-12/2026-12-05-wpt-support-judge-enumerable-internal-slots.md)——后两例反向同族独立印证，机器先例见 part05 `_zwSafePush`（共享原型 index key 分流）。

### 41. CSS 值判定有多条互不知情通道：动刀前先追断言读哪条，门挂到该通道分派枢纽

setProperty shim 写面（宽收落库、回显即断言面）、CSS.supports（known-properties 白名单 + apply oracle 真跑）、cascade 求值面（apply.rs 门）互不知情，只改/只挂其中一条，其余通道行为不变：校验门挂 cascade 面、靶页断言读 CSSOM 写面回显 → 实现正确、单测全绿、靶页零位移；Rust parse 已放宽、插值页仍全灭于 supports 前置门（初始归因误诊成 parse 缺面）。新属性刀动手前先追靶页断言读什么（`cssRules[].cssText`/getter 回显/supports 门）反推执行通道，把门挂到该通道既有分派枢纽（`_zwNormalizeDeclValue`/`__zw_validate_decl_value`/`__zw_style_shorthand_expand`，优先白名单接入 + 分派臂，不新开通道）；白名单接入 = 该属性值首次进入全部通用前置门（random/sibling-index/math/css-wide），接入前用语料最野合法值（非 ASCII/转义/calc）跑全通道探针，不能只测新写的分派臂。本条属探查/挂点核对类验证纪律：原型阶段可先单通道看方向，合入前双通道核全。

依据：[CSSOM 写面 vs cascade 面通道分离——校验门挂错通道零位移](../../../docs/learnings/bugs/2026-11/2026-11-18-cssom-write-face-vs-cascade-gate-channel-split.md)、[CSS.supports 与 setProperty 双通道文法分叉](../../../docs/learnings/patterns/2026-11/2026-11-16-css-supports-vs-setproperty-channel-divergence.md)。

### 42. 比较类断言的期望形只认比较通道的折叠产物——期望形分类与合成目标以 fail message expected 字段（或 fold(expected)）为源，测试名内嵌声明串属输入声明域不是期望形

WPT 插值族 harness 把 expected 串 setProperty 到参考元素再静态 gCS 读回作比较值，静态 apply 拒收的串落 underlying 折叠形；断言文本 `should be [...]` 与 subtest 名内嵌的 from/to 声明串都是折叠前原串/输入声明，不是比较目标。期望形分类、合成串设计、通道绕开判定必须落在折叠域：合成串 ∈ 声明形域、expected ∈ 折叠形域，两域零交集时发射越多损失越大；b0 对折叠伪影键的 Pass 常由巧合对称承载（宽松 parse 塌 0px／echo 通道产折叠形），「某通道可否绕开」的判据是 expected 侧从哪条链折叠而来，不是产出语义是否更正确。判读矛盾先查分类/解析层：未知句式独立成桶、兜底桶可观测，禁止静默并入值形桶。本条属判读/探查类验证纪律，原型阶段可先单跑看方向。

依据：[expected 串经参考元素静态 gCS 折叠](../../../docs/learnings/bugs/2026-11/2026-11-23-wpt-interp-harness-expected-folds-via-static-gcs.md)、[名内声明串不是期望形——形状分类假锚](../../../docs/learnings/bugs/2026-11/2026-11-24-wpt-interp-subtest-name-shapes-are-not-expected-forms.md) 两篇独立印证；同窗 [形态普查正则漏配伪桶](../../../docs/learnings/bugs/2026-11/2026-11-23-wpt-shape-census-regex-miss-phantom-bucket.md) 佐证分类层假源同族。

### 43. 动画/合成代数的连续/离散判据必须按能力开关与端点域分域——一套矩阵判两域必错半边

动画插值与 composition-add 的兼容代数（连续 lerp vs 离散翻转、合成受理 vs 回退）落实现前必须先普查语料页族的**能力开关与域**：`interpolate-size: allow-keywords` 全带（css-values 页族）与全缺（css-sizing 页族）的两代页族对同一形状臂期望相反；composition-add（underlying 在场、端点已预合成 px）与 replace 插值（无 underlying）两域对同一端点对的连续/离散判定可以相反——裸 intrinsic⊕plain 在前者离散跳变、在后者连续符号形；auto 基在 min/max 串化域是合法符号基、在 width/height fold 域恒离散，域分治优于全域统一。一套 compatible 矩阵判两域必错半边，症状是 solo 页全绿、全谱电池大面积 P2F 且首跑 P2F 往往是刀自身的越域（27 P2F 全部消失于分域门），别急着归因 flake。离散判据挂组合失败形而非端点类型；判腿值形先做线性拟合（got 序列对某 lerp(a,b) 拟合吻合＝连续通道在跑），一测即分。

依据：[composition-add 组合代数按 allow-keywords 分域——两代页族同形臂反期](../../../docs/learnings/bugs/2026-11/2026-11-30-composite-algebra-interpolate-size-domain-gate.md)、[sizing 符号插值串化——add 组合域 vs replace 插值域判据分域](../../../docs/learnings/bugs/2026-11/2026-11-30-sizing-symbolic-interp-resolved-value-split.md) 两篇独立印证，后者同日三轮追修同母题复现。

### 44. WPT 电池 A/B 双腿必须同构建 profile 且产物同新鲜度；整页 Timeout＋子测全 Pass＋solo 复跑不复现＝harness 侧死态签名

对照腿与实验腿任一实验条件不同域，超时敏感子测（首个 fire 类 async_test）固定劈叉成「可复现 3/3 抽红、挂点固定」的真 REG 外形：release 基线配 debug 实验臂时红在构建 profile 域，逐臂 bisect 的树集合不覆盖该维度——「红不在任何可 checkout 的源码域」正是 profile/环境错位的归因信号，先对齐双腿 profile 与产物新鲜度（接 #12/#28 的产物证据门）再跑实验与判读。runner 窗口 load 丢失另有死态伪象：页级 Timeout 叠在子测全 Pass 之上、solo 页过滤复跑必不复现，逐臂 bisect 同样全红（红在 runner 会话态不在代码）。「可复现」不构成真 REG 证据；可疑页双臂 solo 复跑、伪象臂差消失（SET-IDENTICAL，接 #39 假回归方向）即环境伪影，不转抄收账。插桩态同此门：流迹/脚手架挂在时序敏感热路径（每次 hide 捕获 `new Error().stack` 一类）等价于改了被测系统，插桩态读数只用于机制定位不用于记账，对账必须以流迹撤除＋重建后的 final 二进制（插桩指纹负向核 0）为准。本条属判读/探查类验证纪律：原型阶段可单腿快跑看方向，收账前双腿同 profile 复跑定谳。

依据：[WPT A/B 双腿 profile 错位伪 REG](../../../docs/learnings/bugs/2026-12/2026-12-02-wpt-ab-profile-mismatch-false-reg.md)、[wpt-runner 窗口 load 丢失死态 wobble](../../../docs/learnings/bugs/2026-12/2026-12-01-wpt-runner-window-load-miss-phase3-wobble.md) 两篇独立印证；同窗 [改 shim 后 stale runner 探针矛盾](../../../docs/learnings/bugs/2026-12/2026-12-01-wpt-runner-stale-binary-probe-mismatch.md) 同族，落 #12/#28 既有维度；同族 [流迹插桩扰动时序敏感族——插桩态 A/B 不可与 clean 态对账](../../../docs/learnings/bugs/2026-12/2026-12-08-instrument-trace-timing-perturbation.md)。

### 45. shim「首算后存档」型缓存必须门控依赖面在场——装载窗首算的兜底值被钉死且纯注册序不翻章

bridge 测试惯序是 `execute(generate_js_dom_shim())` 先于 `register_dom_callbacks`（200+ 测试文件），宿主回调挂载发生在每次 `execute` 开头——shim 装载/首建窗全局没有宿主回调。给 shim 新增任何「miss 落兜底/启发式全链后写 dict 存档」型缓存前必须先问：装载窗首算的值会不会被存档？随后的纯 Rust 注册序（无 apply 无 drain、epoch 指纹不翻）清不清章？两者皆然就必须加宿主在场门（`typeof __zw_get_tag === 'function'` 才写），否则启发式兜底值（id-only sel 恒 DIV 一类）首算即入缓存并存活到期末，症状伪装成宿主侧缺陷：宿主直调全对、绿树单文件覆盖永不绿——毒是缓存机器与装载惯序的乘积，混合树归因判别力有限，先做计算窗/时序判别。在场门生产序恒真、缓存语义零变化，注册后首读 miss 自愈真值；payload 灌注型缓存（宿主缺席拿不到 payload 天然无毒）与仅宿主臂写入的表不在此列。

依据：[shim 装载窗宿主缺席 × 新增缓存机器＝伪真值钉死](../../../docs/learnings/bugs/2026-12/2026-12-03-shim-load-window-host-absent-cache-poison.md)。本条是形制约束、无验证成本，不属于信任边界/防数据丢失，也不是可在原型阶段放宽的验证类——任何阶段默认生效。

### 46. 共享 realm 原型上挂带 per-instance 状态的成员必须 receiver-keyed——闭包捕获只对挂载那一刻的实例正确

worker 五族等接口的成员挂载运行在共享 realm：所有实例共用同一 prototype 对象，成员闭包捕获「mount 时那个实例」的 wctx 会被下一次挂载覆盖，先建实例的一切 bare 读（`self`、定时器序号、错误槽、location）经原型 getter 全部劫持到最新构造者——单 worker 页永不触发（探针全绿），破坏只在嵌套/先后多实例页显形，症状伪装成中继 pending。规则：per-instance 状态一律挂载时落接收者可见的隐藏槽（`_k<刀>*` 前缀不与 idl 成员名冲突），成员 getter/setter/op 先品牌门（`this` 非实例恒抛）再按 receiver 解析状态，闭包捕获值只兜底 `this` 缺席/装箱形；`self` getter 直接 `return this`，`with(self)` 编译体 `.call()` 同样传接收者。共享对象（原型、跨实例注册表、单例 host 对象）+ per-instance 状态＝必须运行时从 `this` 解析；同类必复现面：MessagePort/BroadcastChannel 通道族挂载、Worker.prototype 共享复用（R3089 族）。本条是形制约束、无验证成本，不属于信任边界/防数据丢失，也不是可在原型阶段放宽的验证类——任何阶段默认生效。

依据：[共享 realm 原型成员挂载必须 receiver-keyed，闭包捕获即 misroute](../../../docs/learnings/patterns/2026-12/2026-12-03-shared-realm-proto-members-receiver-keyed.md)。

### 47. shim 拼接体只有一层闭包：part01–part06 闭包内互见，part07+ 全局域只准消费 globalThis 公开面

generate_js_dom_shim 把 part01…part18 按 include_str! 序拼成单脚本，但作用域只有一层：part01 首 `(function(){` 到 part06 尾 `})();` 才闭合，part01–06 顶层声明共享这层闭包跨文件互见；part07+（part01c–h、part02a、part07–18）运行在全局域，新块引用闭包内部符号＝运行时 ReferenceError（症状先像拼接顺序或提升失效，先 `grep -n '^})();'` 定闭合行，再对符号定义点/消费点做闭包内/外归位，勿先怀疑拼接序）。需要在 part07 boot 赋值前生效的属性形改装（data→accessor）必须落闭包内且早于 part07，boot 侧用 `Object.getOwnPropertyDescriptor(globalThis, prop)` 探测 accessor 已挂即让位，否则 boot 赋值把 accessor 静默顶回数据属性。本条是形制约束、无验证成本，不属于信任边界/防数据丢失，也不是可在原型阶段放宽的验证类——任何阶段默认生效。依据：[js_dom_shim 闭包边界：part01 起、part06 尾闭，part07+ 全部闭包外](../../../docs/learnings/bugs/2026-12/2026-12-04-js-dom-shim-closure-boundary.md)。

### 48. shim 接口物化与原型链接线必须把「静默缺席」当默认失效面——链挂紧邻依赖定义、不并入防御 try/catch，钉测对每个物化对象断言全链 instanceof

shim 接口面缺口全部无信号：链挂行 `Object.setPrototypeOf(X.prototype, …)` 早于 X 全局空壳定义（同文件分属不同刀注释块时高发）时，`.prototype` 属性访问 throw 被包裹接线的防御性 `try {…} catch (_e) {}` 吞掉——语法门、运行时扫描、其余接口链全绿，唯独该原型链从未设置（排查形：`instanceof` 恒 false 而 `typeof 全局 === 'function'`，先核链挂行执行时序再查物化点 prototype 引用是否同一对象）；接口常量全局（`CSSRule.*` 族）缺物化点时，引用它的上游页在首个引用点 ReferenceError 整页中止，同案前面不引用该全局的断言照常通过，症状伪装成「条目在但断言不认」，页级伪案（harness 只记 1 个页名案 Fail）是早期崩的伴生标记，补齐后案基暴涨不是回归。规则：链挂行紧邻空壳定义之后、不与同链其他接口合并成块；物化接口时同步核对常量全局与 `instanceof` 可达性；常驻钉测对每个物化对象断言 `instanceof <祖先>`（只断言叶子不够——@media 链通、@supports 链断靠两臂钉测才定位）；语法门后加链挂存在性 grep（`node --check` 只验语法）。WPT 勘形第一步永远是读 fail message 原文分拣崩溃形（ReferenceError/TypeError＝面缺口，按机制假设改机制必空转）与值不匹配形。接线/钉测半区是形制约束、无验证成本，任何阶段默认生效；勘形 message 分拣半区属探查纪律，原型阶段可先单跑看方向。依据：[try/catch 吞接口链挂 throw＝原型链静默缺，钉测 instanceof 才暴露](../../../docs/learnings/bugs/2026-12/2026-12-06-try-catch-swallows-prototype-chain-wiring-order.md)、[shim 缺全局接口＝引用页首个引用点整页全灭的勘形指纹](../../../docs/learnings/bugs/2026-12/2026-12-06-shim-global-interface-missing-referenceerror-fingerprint.md) 两篇独立印证。
