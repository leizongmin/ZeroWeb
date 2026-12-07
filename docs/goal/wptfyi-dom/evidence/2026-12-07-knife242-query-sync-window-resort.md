# 刀k242：querySelector/document 域 host 视图同步窗重排 stale 收口

日期：2026-12-07　流：wptfyi-dom　前序：刀k240（probe2 挂账 T2 `qs=o1`）、刀k241（收编 9b088d717）

## 挂账来源

k240 probe2 T2（`o2.after(o1)` 同父移动后同步窗）：`kids0=o2`（子节点序已新）但 `qs=o1`（querySelector 首命中仍旧序）——apply 后自愈（T3 起 `qs=o2`），证明查询面是**独立消费面**，k241 未触。

## 机制定谳链（k241 bin e44eaeb8 上四步 probe 递进）

1. **probe1 现状确认**：T1init/T2sync/T3mt/T4settle 四时点 dump order/kids0/qs/dq/ih/oh——同步窗 qs/dq stale、T3 自愈＝独立消费面成立。
2. **排除序列化源假设**：T2sync 加 ih/oh 面后显示 `ih(180)=2first/oh(207)=2first`——序列化融合臂（`_zwFusedInnerHtmlSel` 四门）已消费 live 新序；stale 只在查询面。
3. **分派 dump（probe2）**：`fnEl`/`fnDoc` 函数源定位——element.querySelector 走 part04（sel-based→host 子树查询），document.querySelector 走 part06；`proto=false/own=false`＝sel proxy 不挂 shim Element.prototype，经 get trap 分派。
4. **读实现定位 stale 环**：两域查询最终消费 `__zw_query_match`/`__zw_query_match_sub`/`__zw_query_all`/`__zw_query_all_sub`（引擎树快照，重排不感知）——同步窗 shim live 视图（槽链/live link）已新、引擎快照恒旧。

## 根因

查询面（qS/qSA document+element 两域五路径）命中列表来自引擎树快照，同步窗内快照序＝移动前旧序；k241 修的漏斗写序、序列化融合臂都已是 live 权威序，唯独查询消费面缺重排维度。历史 stale 剔除门族（s81 id 约束/k39 attr 约束/s44 pendingRemoved/SIH 分派/R51c/R145/R161/R322/R331）只剔「已移出」项，不管「仍在册但次序错」项。

## 刀面（复用现成设施，+92 行，域外不扩）

- **门** `_zwK242MovesActive()`（part05）：`_zwPendingByParent` 桶含**当代（`stamp === _zwApplyGeneration()`）记账项**即开——项类型无关（sel 项臂 22438 `_zwSelPendingParent` 槽、handle 项臂 22374 域反链、fragment 展开项都同样使 live 序新于引擎快照序）；`_zwPSDEpoch@gen` 缓存键（epoch bump at 20723，stamp 盖 at 20762）。
- **首轮门判据教训**：初版门特判 `_zwSelPendingParent` 槽（sel 项臂唯一写入点）——probe1 复验不生效（T2sync qs 仍 o1）。probe3 诊断转储（`globalThis.__zwK242Dbg` 桶全貌）定谳：ID 面＝o1/o2 双 sel proxy（sel 串 21/15 字符、无 handle）——「宿主走 handle 臂」假设证伪；真因＝初版门特判槽位而 probe1 场景首项有槽（s0slot=true）门应开……复判＝落盘版门漏 stamp 检查＋特判结构，重建修正门为「当代 stamp 匹配桶 added 非空」后 T2dbg found=true 门开。
- **比较器恒 0 定谳（共享路径 bug，s81 引入即带）**：门开后换首仍不生效——QSDbg 逐步转储（`__zwK242QSDbg`）：hit0 旧首／allRaw 引擎旧序／**mapped=2 反查成功**／firstSel 仍旧首／**cmpSelf=0**。读 `_zwDocPosCmp`（s81 95c8f7503 引入）发现 b 链循环游标笔误 `n = __zw_parent(bs)`（恒取 bs 非 n）＝死循环至 64 上限、bc 填满重复父串、公共前缀匹配失败 → 恒退 0（稳定排序保插入序）。s81 pull-in 归并域插入序恰等树序未暴露；k242 同步窗重排为首个真依赖翻序的消费面。修复＝游标 `__zw_parent(n)`（a 链同形）。
- **排序** `_zwK242ResortProxies(list)`（part05）：stable sort by `_zwDocPosCmp`（part05:12275 live 视图树序比较器——k241 修复后权威序；同父移动父链引擎/视图恒等，indexOf 子序即权威）。ES2019+ sort 稳定＝比较器 0 返回不扰动引擎快照基序。
- **五处插入**：
  - part06 document.querySelector（SIH 分派后）：门内 `__zw_query_all` 全查→重排→`hit.__zwSelector !== hit` 换首。
  - part06 s44 全查重扫分支：`_s44list` 同门重排后回填。
  - part06 document.querySelectorAll：k39 attr 剔除（`out161`）后同门重排（R161 pending 归并产物不在域＝不扩）。
  - part04 element.querySelector：`__zw_query_match_sub` 命中后、s81 前：子树 `__zw_query_all_sub` 全查→重排→换首。
  - part04 element.querySelectorAll R331 路径：`_s81hl` 同门重排（R322 桶归并路径不扩＝挂账）。
- **spec 链接**：https://dom.spec.whatwg.org/#dom-parentnode-queryselector （匹配须按树序返回首个）；qSA 树序同源。

## 验证

### probe1 复验（zz-k242-probe1，label6 > fancy-input 双宿主 fixture，T2=`o2.after(o1)`）

k242 干净终版 bin（md5 `4e4f3438`，诊断删除后拼接体 `c7fc6bd0` SYNTAX-OK）：

| 时点 | order（子序） | kids0 | qs（element 域） | dq（document 域） | qsa | ih/oh |
|---|---|---|---|---|---|---|
| T1init | [o1,o2] | o1 | o1 | o1 | [o1,o2] | 1first（恒） |
| **T2sync** | [**o2,o1**] | o2 | **o2 ✅** | **o2 ✅** | **[o2,o1] ✅** | 2first（恒） |
| T3mt | [o2,o1] | o2 | o2 | o2 | [o2,o1] | 2first |
| T4settle | [o2,o1] | o2 | o2 | o2 | [o2,o1] | 2first |

同步窗 stale 收口达成（k241 bin 现场 T2sync qs/dq 恒 o1）；稳态 T1/T3/T4 与基线零扰动。EXIT=1＝assert_true(false, dump) 判读壳预期形。

### 门与比较器迭代（三轮构建三步定谳，全程 runtime 转储取证）

1. 初版（`_zwSelPendingParent` 特判门）不生效 → probe3 ID 转储：o1/o2 双 sel proxy（假设「宿主走 handle 臂」证伪）。
2. 门改「当代 stamp 桶 added 非空」→ T2dbg found=true 门开、换首仍不生效 → QSDbg：mapped=2（`_zwQueryWrapIdentity` 反查成功）＋cmpSelf=0（比较器盲）。
3. 比较器 b 链游标笔误修复 → cmpSelf=-1、firstSel=o2、hitNow=o2；probe1 三面全翻。

### solo 配对守绿（比较器修复波及面＋查询面 blast radius，双臂页面级判读）

arm A＝`/tmp/k241bin-rebuild`（a65f9395）vs arm B＝`/tmp/k242-bin`（4e4f3438），`dom/nodes` 四页逐页单独调用（多文件合跑静默截断先例）：

| 页 | arm A | arm B | 判 |
|---|---|---|---|
| ParentNode-querySelector-All.html | 1975P/0F | 1975P/0F | 恒等 ✅ |
| Element-matches.html（s81 域——比较器修复波及面） | 669P/0F | 669P/0F | 恒等 ✅ |
| DocumentFragment-querySelectorAll-after-modification.html | 1P/0F | 1P/0F | 恒等 ✅ |
| ParentNode-querySelector-All-content.html | 1P/0F | 1P/0F | 恒等 ✅ |

REG=0。s81 pull-in 归并域（`_zwDocPosCmp` 恒 0 时代取得 REG=0 的面）修复后零漂移——恒 0 退化在这些页的插入序恰等真树序，修复翻序未触发任何行为变化。

### 判读 bin

- arm A＝`/tmp/k241bin-rebuild`（md5 `a65f9395`，HEAD f5ffbd9fa 干净树重建＝k241 行为面，含 s81 比较器笔误基线）
- arm B＝`/tmp/k242-bin`（md5 `4e4f3438`，k242 刀面＋比较器游标修复）
- 编排＝`/tmp/k242-ab.sh`：双 bin md5 门禁＋探针页在树预检 ABORT＋test-guard 2400s 墙钟，dom→wc 双语料四腿串行。

### 电池 A/B 页面级判读（python 直读原始日志逐页 P/F/T 表，页面级带页名为权威）

**dom 语料（388 页）**：armA 60320P/3F/4T、armB 60224P/3F/4T——GONE=0、NEW=0、Δ 仅 Range-mutations 双页 P 计数抖动（dataChange 742→664、replaceData 762→744，**F/T 恒等**＝已知截断噪声族）。**F/T 页集双臂完全一致**（Event-disabled 族 3＋idlharness 1F＋Range 双页 T＋cross-origin T＝k241 轮既有集）。**REG=0，增益 0**（dom 语料无同步窗移动查询场景的正式页——增益域在 wc）。

**wc 语料（363 页）**：armA 17971P/204F/9T、armB 18078P/205F/8T——页面集 363/363 恒等。F/T 页集差异恰 1 页：

| 页 | armA | armB | 判 |
|---|---|---|---|
| custom-elements/form-associated/ElementInternals-target-element-is-held-strongly.html | 0P/**0F/1T** | 0P/**1F**/0T | T/F 时敏翻转＝非刀面责任（见归因链） |
| shadow-dom/declarative/gethtml.html（ΔP） | 3436P/0F/1T | 3543P/0F/1T | 整页 Timeout 页预算截断浮动族（T 双臂恒 1、F 恒 0、纯 P 计数漂移 +107≈3.1%）＝已知噪声，**不计增益** |

**ElementInternals 翻转归因链**：k241 真 bin（e44eaeb8，k241 轮电池）该页＝**Fail**（`Target element … doesn't get GCed`）；本轮 armA（k241bin-rebuild a65f9395＝f5ffbd9fa 组合态，含渲染流 R5601）＝Timeout；本轮 armB（k242）＝Fail＝**回到 k241 真 bin 行为**。GC 时敏页与查询面无语义交叠、k242 未触该域；T 归 rebuild face 组合态/负载偶然。armB F 集 205 行＝k241 轮「Fail 集 205 行恒等」记录零漂移。**双席互证**：观察席 solo 双臂复跑该页（k241bin-rebuild vs k242-bin 单页各一腿）字节级 IDENTICAL（同 Fail 同 assert 消息）＝k241/k242 bin 在无电池负载下行为恒等，独立坐实「非刀面责任」（/tmp/k242-solo-held-strongly-{A,B}.log）；编排席补双臂各 3 抽样同态（P1/F5/T0 ×6，/tmp/k242-wob-held-{A,B}-{1,2,3}.log）＝恒等三重坐实。

**wc REG=0，增益 0 → census 92,668 保持**（距 DC-3 ≥94,093 = 1,425）。刀面语义收益在同步窗行为正确性（probe 三面），正式语料无同步窗移动查询的失败页可翻——增益预期为零与判读一致。

## 环境备注

- 构建曾被兄弟流坏提交阻塞：46dbfa871（渲染流刀 R5600）引入 `crates/css-parser/src/values/mod.rs:22` 悬空 `pub mod parse_rule_behavior;`，实现文件未入库 → 本地 main 无法 cargo build。解除＝兄弟流 R5601（2287533c5）同刀补齐文件（blob bd63f0a0），pull --rebase（stash shim→pull→pop）后主树完整；隔离 worktree 路线（注释绕过）废弃清理。兄弟流另在 docs/learnings/bugs/ 记了「mod 声明与新文件须同提交」教训。
- 探针页 zz-k242-probe1/2/3.html 位于 wpt-data（.gitignore:93 整目录忽略）——k241 先例＝不入库跑后删除；本轮 probe3（门内部转储壳）同族，电池发射前由编排脚本预检确认全删。
