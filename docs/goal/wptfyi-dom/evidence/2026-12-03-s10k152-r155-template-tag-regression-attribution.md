# r155 两钉回归归因链（s10k152，2026-12-03，刀主席席）

## 症状
- `test_template_clone_checkbox_activation_r155`（part21.rs:~2544）红：
  got `tpl:yes|tn0:DIV|...|SEQ:HTML:-:selhtml,HEAD:-:selhead,BODY:-:selbody,DIV:tpl:sel#tpl,DIV:tc:sel#tc|...|content:string|elems:0`
- `test_label_span_click_forward_r155` 红：got `checked:false|acts:0`（LABEL 转发链死）
- 两钉在 fbcd5e546（pre-k129）绿、d5bb9076f（k129 终态）绿、666440eba/HEAD 红。

## 归因批（worktree 私有 CARGO_TARGET_DIR=/home/lei/work/zw3-k127anchor/target）
| 点 | 树 | 结果 | 判读 |
|---|---|---|---|
| anchor | fbcd5e546 | EXIT=0 两钉 ok | 回归晚于 pre-k129 |
| bisect2 | d5bb9076f | EXIT=0 两钉 ok | k129 非引入者 |
| bisect3 | 8824d897b | EXIT=101 **编译失败**（16×E0308，part94 修的面） | 非行为证据，作废 |
| 行为链 | 666440eba | 红（既有证据） | part94 未动 part21 ⇒ 引入者=刀127 本体（273f2b7c6）行为代码 |

**订正**：`_zwTagFast`/`_zwTagCache`/`_zwP39TagSeen` 机器（part03 tag 快查 dict＋part05 表＋双 epoch 章）全是刀127 本体引入（273f2b7c6 是 part03 该串唯一 -S 命中）；无「远端29 并入」发生在 d5bb9076f→273f2b7c6（后者 parent 即前者）。回归窗行为差=刀127 全部文件。

## rebase 字节差
8824d897b vs 273f2b7c6：**唯一差异文件=part18-exclude-idl.js（147 行）**——刀127 的 part18 改动与 k129「接口对象裸调包装臂」（_k129WrapHost/_k129HostWrap，含 HTMLTemplateElement）在 rebase 合并；v2 链修环守卫由 `if (_k126ChainBlock[iName]) return;` 改为内联条件＋k129 链半臂解锁。其余 shim/bridge/dom 文件 rebase 前后逐字节恒等。

## 宿主/shim 分层实证（HEAD 主 clone 诊断，仪器化临时件已编号 __zw127*）
1. zero-dom 层三探针（crates/dom/tests/k155_template_id_probe.rs）全绿：全文档 parse、`query_selector_all('*')` 枚举（template:tpl）、body-context fragment parse、local_name——**zero-dom 干净**。
2. `__zw_get_tag('#tpl')` 直调＝'template'；`__zw_query_all_tagged('*')` payload＝`#tpl\x1ftemplate`——**宿主全对**。
3. `_zwTagFast('#tpl',null)`→`_realTag`＝'DIV'（`__zw127Log`）；`_zwTagCacheSet` **从未被调用**（`__zw127SeedLog` 空）＝表恒 null；`_realTag` 宿主臂**从未为 '#tpl' 运行**（`__zw127HostLog` 无键）。
4. **`typeof __zw_get_tag`（闭包内）＝'undefined'**（`hastag=`），而测试脚本全局直调可用——闭包与脚本作用域对同一全局可见性分裂（ghastag=globalThis 对照探针在飞）。
5. 推断链：宿主臂跳过→`_realTag` 落尾分支 `_tagFromSel('#tpl')` 启发式恒 DIV；html/head/body/#tc「正确」纯属 tag 形 sel 启发式碰对，#tpl/#tc id-only 形恒 DIV。LABEL 钉同根：#lb id-only→DIV→非 LABEL→转发死。
6. tn0:DIV 亦解释 content getter 落 string 臂（tag 门 TEMPLATE 不中）→ elems:0。

## 待决
- ~~part18 混合覆盖腿~~ **作废**：ghastag 判别落地后 part18 免嫌（毒在刀127 本体缓存设计），批已中止（叶先 -9，worktree 复位绿树）
- ~~ghastag 对照~~ **已完成**，判据见下
- 工作树 WIP（刀127.2 deep 扫 part06＋part215 钉5）与本轮修复分开提交

## 判别落地（/tmp/k127-ghastag-out.txt，03:42）

got 关键段：`logtpl:DIV@#tpl|null|hastag=undefined|ghastag=undefined|realm=-|STAGE:host:head@head|HOSTLOG:never|SEEDS:none|tn1:DIV|content:string|elems:0`

- **ghastag=undefined（与 hastag 同条日志）**＝首算时 global 属性真不存在——遮蔽/改写假说出局，**时序理论定谳**
- `STAGE:host:head@head`＝注册后另一条计算（sel='head'）宿主臂**同作用域命中工作正常**——两个计算窗分裂的直接证据
- `HOSTLOG:never`＝'#tpl' 的宿主臂从未运行（缓存命中不再进 _realTag 宿主臂）
- 静态排除补全：shim 全 parts 无 var/let/const/function/形参位 `__zw_get_tag` 声明（参数位 pattern `\(...__zw_get_tag` 亦空），无 with 包裹，IIFE 无参

## 机制定谳

1. bridge 测试惯序＝`execute(generate_js_dom_shim())` 先于 `register_dom_callbacks`（200+ 测试文件）；宿主回调挂载发生在**每次 execute 开头**（v8_runtime.rs execute_with_catch，挂当时已注册的全表面），r155 的 shim 装载窗全局无宿主
2. 装载/首建窗内某路径对 '#tpl' 调 `_zwTagFast` → `_realTag` 宿主臂条件 `typeof __zw_get_tag==='function'` 不成立 → `_tagFromSel('#tpl')` 启发式 DIV → 刀127 新增的 `_zwTagSeenFast` **全量存档**（含启发式值）
3. `register_dom_callbacks` 纯 Rust 无 JS、无 apply/drain → epoch 指纹（g/aa/al/pg/ra/rl）不翻 → `_zwP39EpochSync` 不清章
4. 测试期：全局已挂载（hosttag:template、PAYLOAD 含 `#tpl\x1ftemplate`），但 `_zwTagFast` 缓存命中直接返 DIV；content getter tag 门 TEMPLATE 不中 → string 臂 → elems:0；LABEL #lb 同根 → 转发断
5. rebase 的 part18-exclude-idl.js 无辜（毒在 8824d897b 就有的刀127 本体缓存写入设计）

## 修复（本席，part03.js `_zwTagFast`）

存档门：`if (typeof __zw_get_tag === 'function') { ..._zwTagSeenFast[k] = t; }`——宿主缺席窗不写缓存。挂载全表面原子（execute 开头先于任何脚本），单门即判回调面在场；生产序（register 先于 shim）恒真、缓存语义零变化；宿主在场但 miss 的 DIV 兜底窗仍由 epoch 翻转服务（只拦「宿主不在场」伪真值）。自愈：注册后首读 miss → 宿主臂真算 → 正确值入缓存。

## 收口

- 修复验证：test-guard 包裹 `cargo test -p zero-engine --lib -- r155` → **2 passed 0 failed**（FIXEXIT=0；修复前同钉 2 failed）
- 提交：c09088bde → pull --rebase（stash 中转，patch 备份 staged/unstaged 双恒等核验）→ **a34c99238 已推送**（仅 part03.js +15/−2；part215 钉5＋part06 deep 扫 WIP 留暂存区走下阶段）
- 门禁：lei-pre-commit-guard PASS（0 发现 0 提醒，隔离子席扫描）；fmt --check 提交面零 .rs 变更
- 归因探针脚手架 crates/dom/tests/k155_template_id_probe.rs 已删（发现录本档；r155 双钉即常驻回归）
- 下阶段：~~全量 zero-engine lib 回归批~~ **已完成**，刀127.2 deep 扫＋钉5 **已落库**（见下）

## 刀127.2 deep 扫链收口（刀主席席，03:55-04:05）

- **净 HEAD 基线批**（zw3-k155bisect @ a34c99238，anchor 私有 target，test-guard）：4521 过 / **12 红**。对账：8 稳定红（s45/s46/s47/r138/t54/r41/r2979/wc_m1）与 WIP 树全量批逐名恒等＝**既有红，修复零回归**；另 4 红（m3s1×2/m3s4/named_access_s42）全为 `Cannot read properties of null` 形（iframe 成熟窗/历史导航）＝load ~240 竞争翻片类，跨轮不稳定（WIP 轮恰绿）。s46 为自然红立项（96b7f625d 自述）；s45/s47 红值即其诊断消息所述漏斗/消零门缺口（挂账保留）。
- **WIP 恢复**：兄弟席 pull --rebase stash 中转致树假清空——`stash@{0}: k127.2-wip-transit2-attrib`（part215 +99＋part06 +88 合并态、无 part03 混入）apply 恢复（stash 保留为备份，内容已被 e54e559c7 完全取代）。
- **钉5 验证**：`gebi_sih_selpath_deep_id_k127` 绿（WIP 二进制热跑）；part215 钉①-④两树皆绿；s45/s46/s47 失败值 WIP 树与净 HEAD **逐字相同**＝deep 扫对 stale 观测钉中性。
- **part06 delta 全 4 hunk 核对**：`_zwPendingDeepFind` helper＋qS '#id' 臂＋qS 纯 tag 臂＋QSA tag 臂（合并去重换**对象身份 Set**——解析产物 proxy 无 handle/id 字符串键不可判同，k121 钉③ qsa:2 双计实证面的合并侧闭合）。
- **门禁与提交**：fmt --check 净（part215 .rs 含入）；lei-pre-commit-guard 隔离子席 **PASS**（2 文件 187 行 0 发现 0 提醒）；commit **e54e559c7** → pull --rebase 无 op（origin 仍在 a34c99238）→ **push 成功**（a34c99238..e54e559c7）。在飞兄弟批核属他 clone（/proc cwd=/home/lei/work/ZeroWeb）无共享冲突。
- **经验沉淀**：`docs/learnings/bugs/2026-12/2026-12-03-shim-load-window-host-absent-cache-poison.md`（装载窗宿主缺席 × 存档型缓存＝伪真值钉死；双 typeof 探针判遮蔽 vs 缺席；混合树归因对机制交互型毒判别力有限的教训）。
- **飞书**：deep 扫链落库通知已发（LARK-OK，im +messages-send run-rules 形）。
- 挂账不变项：后代复合形 `querySelector('A B')` 无 pending 回落臂（钉5 (d) 维持）；qSA('#id') 形态臂；s45/s46/s47 漏斗/消零门缺口（各自钉面诊断消息已载根因方向）。
- **核验席注意**：/tmp/k127-arm.bin（02:29）与 /tmp/k127base-arm.bin（02:02）为**修前**冻结 bin（早于 a34c99238 03:47），非在飞语料批，勿按家族 glob 误判 busy；census 应以 a34c99238+e54e559c7 后重建计。引擎侧本轮收口后建议先 census 测量再开新引擎刀（挂账簇次序由新失败簇定）。
- learning 文档已入库推送：**317a5ca8d**（docs(learnings) 单件 35 行，guard PASS blob 67f2eb76a；chair 状态文件确认该件归本席笔迹不代提交）。工作树全净。
