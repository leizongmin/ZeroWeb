# 刀79 · dom idlharness 接口面解锁 — canonical 电池收账（s10k91）

日期：2026-11-29（UTC 时间线 17:10–17:28Z）
刀体 commit：`853a8ebad`（feat(runner) 刀79，rebase 前号 `1b1987c62`，字节恒等）
合并树：`5520d28ab`（兄弟席刀79b AnimationEvent ctor，其判读域独立，见其 master.md 条目与 [证据](2026-11-29-s10k91-knife79b-animationevent-ctor-webidl.md)）
域内二进制：release runner md5 `0eada9a2396e`（合并树重建，chain91b 逐腿 md5 断言零漂移）

## 刀面

- runner 收集面（`tests/wpt-runner/src/testharness.rs` +82 行）：`dom/` 顶级 `idlharness.any.js` / `idlharness.window.js`（含 `?include=Node` / `?exclude=Node` 两 META variant，R329 逐 query 先例）入 dom 语料；META support 内联（resources/idlharness.js + common/subset-tests-by-key.js）＋ `any_js_window_wrapper` 包窗。
- 语料资产常驻化（`fetch-dom-subset.sh` +16 行）：`resources/idlharness.js`、`resources/webidl2/lib/webidl2.js`（UMD dist → `resources/WebIDLParser.js` 别名）、`common/subset-tests-by-key.js`、`interfaces/{dom,html,fullscreen}.idl`（webref 提取生成物，2026-10-22 用户裁决③ webgl 先例同配方，pin `31597693` 域）。

## 净树 solo 基线（trial2，bin `f967b65eeda7`＝`1b1987c62` 域）

| 页 | P | F | 行数 |
|---|---|---|---|
| dom/idlharness.any.js | 724 | 1,945 | 2,669 |〔订正 2026-11-29 刀80：此行误记池合计为单页，实为 202/555/757，见文末订正段〕 |
| dom/idlharness.window.js?include=Node | 210 | 403 | 613 |
| dom/idlharness.window.js?exclude=Node | 312 | 987 | 1,299 |
| 合计 | **1,246** | **3,334** | 0T |〔订正：实为 **724P/1,945F/2,669 行**，见文末订正段〕 |

## chain91b canonical 电池（合并树 `5520d28ab`，bin `0eada9a2396e`）

| 腿 | 结果 | 门 |
|---|---|---|
| san | 778 行，与 s10k79 基线**逐行恒等**（diff 空） | ✓（rc=2 常态形） |
| dom | **58,103P / 1,955F / 6T**（对刀78 canonical 57,184P/10F/7T：ΔP+919＝池+724＋抖动带+195〔刀78 已立档 ±273〕；ΔF+1,945 全部为新池页；ΔT−1） | 旧 F 名册 **10 键逐行恒等**（events 5＋nodes 4＋traversal 1）✓；T 6 页全在 Range-mutations 截断噪声族（deleteData 本轮完成＝7→6 浮动）✓ |
| tt | 2,288P / 14F / 18T（基线 2,290P/14F/18T：F/T 名册恒等，P −2 带内） | ✓ |
| ref | rc=0 | ✓ |

idlharness 池电池分解（含截断形，注意两处数字巧合防误读）：

| 页 | 电池 P/F | solo 对照 | 形 |
|---|---|---|---|
| any.js | 202P/555F（757 行） | 724P/1,945F（2,669 行） | **页预算截断**：757/2,669≈28%，P 占比 26.7%≈solo 27.2%＝净截断 |〔订正：solo 对照列误填池合计；solo any.js＝202P/555F/757 行与电池逐字节恒等，截断形不存在，见文末订正段〕 |
| window?include=Node | 210P/403F（613 行） | 恒等 | 全量 |
| window?exclude=Node | 312P/987F（1,299 行） | 恒等 | 全量 |
| 池合计 | **724P/1,945F** | 1,246P/3,334F | 巧合①：电池池 P 合计 724 == solo any.js 单页 P 724；巧合②：电池池 F 合计 1,945 == solo any.js 单页 F 1,945（成分不同：555+403+987） |

## census

**84,781 → 85,505（+724，电池交付面）**；距 DC-3 校准线 ≥94,093＝**8,588**。
挂账可回收池：idlharness.any.js 页预算截断持有 **−522P**（solo 已证可达，电池 any.js 页 202P/724P）——未来若上调 dom 腿页预算或以 solo 腿收池可入账。〔订正 2026-11-29 刀80：本挂账撤销——−522P 系池合计误记为单页的算术伪影，对应行数不存在，见文末订正段〕
刀79b +23P 在 css-animations 族面，不入本 goal dom 头数（其条目已自行记族面账）。

## 失败形态 census（刀80 侦察，solo trial2 any.js 1,945F 域）

| 形态 | 条数 | 刀80 对应 |
|---|---|---|
| `assert_inherits: property found on object`（成员以 own 形态落实例，proxy get trap 直供） | 556 | 成员改挂接口原型（非 own） |
| `assert_inherits: not found in prototype chain` | 243 | 同上 |
| `The prototype object must have a property "X"` | 223 | 原型成员挂载主体 |
| `interface prototype object missing non-static operation` | 188 | 同上 |
| `property should be enumerable` | 206 | enumerable 位（注意 R3046 for...in 零进钉的交互面——枚举钉针对实例 own 槽，与原型成员 enumerable 交互需动手前核 bundled idlharness.js 判据原文） |
| `X.prototype should not be writable`（接口对象 prototype 槽可写） | 112 | `Node.prototype = {}` 直赋形（part03.js:1660）改 defineProperty 非写 |
| 接口对象静态成员缺失 | 82 | 静态面 |
| `assert_throws_js`（必参操作不抛） | 30 | 参数 arity 检查 |

接口簇 Top：Node 469F / Document 246 / Element 188 / Event 141 / Range 136 / XPathResult 91 / EventTarget 62 / CharacterData 54。
刀80 候选＝接口原型成员挂载：前五形态合计 ≈1,416/1,945 ≈73%，三 variant 合计池 3,334F 同比例 ≈+2,400F 潜在回收（实际以刀80 判读为准）。

## 执行域插曲（双席并发，协议兑现记录）

1. **chain91 混合二进制 ABORT**（00:43Z 发射）：san 腿构建窗被兄弟席 part05.js WIP（mtime 00:42:46Z 早于发射 58s）换字节＝混合二进制；按后射者协议叶杀本席链（pgrep -af 核 cmdline 归属后 -9），未触碰兄弟进程；chain91 全腿日志作废。
2. **刀号撞号三查**：兄弟席 /tmp 探针名 `s10k91-k79-*` 与本席刀79 撞号——本席 commit 在先（00:42:52Z `1b1987c62`），兄弟席按协议取 **79b** 后缀消歧（双席各出一查＋账本对齐，第三查 /tmp NOTICE 兜底）。
3. **autostash 索引态干扰**：本席 `git rebase --autostash`（pull origin 两笔 html-semantics docs 提交 1aee90538/1fca3f10c）的 pop 把兄弟席已 staged 的 part05.js/master.md 抹成未暂存（内容字节无损，evidence 新文件 staged A 存活）；账本即时落补救命令（commit 前重 add），兄弟席按提示重 add 后刀79b 完整落树（5520d28ab 含刀体＋master.md＋evidence 三面）。
4. **逐腿 md5 断言升级**：chain91b 脚本每腿前断言 bin md5＋腿后复核（expect `0eada9a2396e` 全程零漂移），混合字节窗从此腿级可检。

## 判读脚本与原始日志

- 链日志 `/tmp/s10k91-chain91b.log`；逐腿 `/tmp/s10k91b-leg-{san,dom,tt,ref}.log`
- F 名册对比件：`/tmp/s10k91b-dom-baseline-froster.txt`（刀78 canonical 10 键）vs `/tmp/s10k91b-dom-now-froster.txt`（本轮 10 键，diff 空）
- solo 基线日志 `/tmp/s10k91-idl-trial2.log`
- 协调账本 `.acceptance/dps/s10k91-coord.md`（abort 注记 / 撞号协议 / rebase 干扰补救 / 发射注记四段）

## 订正（2026-11-29，刀80 判读时发现并实证）

上表「净树 solo 基线」的 any.js 行与「合计」行系**池合计误记为单页**的级联误读，四处伪影一并订正：

1. **实测**（trial2 日志逐段重取，`grep -E "^(Pass|Fail) " | awk '{c[$2" "$1]++}'`）：any.js＝202P/555F/757 行；window?include=Node＝210P/403F/613 行；window?exclude=Node＝312P/987F/1,299 行；**池合计＝724P/1,945F/2,669 行**。
2. **电池==solo 逐字节恒等**：trial2 any.js 段与 chain91b 电池 any.js 段行集 comm 零差（`comm -3 | wc -l`＝0）；三页行数逐页相等（757/613/1,299）。截断形不存在。
3. **原「−522P 挂账」撤销**：724−202＝522 的差值来自把池合计（724P）当 any.js 单页值再与真单页值相减；2,669 行 any.js 形态在全部留档日志中从未存在。
4. **原「两处数字巧合」段即误读烟枪**：池合计 P/F「恰好」等于所谓 solo any.js 单页 P/F，因为两者本来就是同一个量（trial2 日志的 total 行）。
5. census 交付面 **+724 不受影响**（电池池 724P 真实交付）；刀80 判读以池合计 724P/1,945F 为刀79 基线。

方法教训：逐页计数必须按日志页段（`$2` 页名）分段统计后人工核对行数加总；池 total 行不可直接抄入单页表格。
