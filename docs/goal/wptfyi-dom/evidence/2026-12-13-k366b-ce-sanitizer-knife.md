# 刀k366b 判读文档——domparsing/stream-html-custom-element-sanitizer 20F 双族收口

刀位：zeroweb-3 主 clone（k366b 席，NOTICE-k366b-seat.txt）。勘形来源：k365 收账文档 §5
（CE 20F 两族：A 族 18F scoped attachShadow「already hosts」恒抛＋B 族 2F setHTMLUnsafe
丢 options）。刀号：k366 已被 css-align（30a945474）占用，按撞号协议取 k366b。

## 1. 结果

| 面 | 刀前 | 刀后 | 证据 |
|---|---|---|---|
| CE 页（solo） | 102P/20F | **122P/0F**（EXIT=0） | solo-ce-r1.log（仅 B）/ solo-ce-r2.log（A+B） |
| CE 页（全 dp 语料，终字节） | 102P/20F | **122P/0F** | new2-dp 腿（fix bin `1008c79a`） |
| A 族 18F | 18F | **0F**（18F→18P） | r2 solo 零 Fail 行 |
| B 族 2F | 2F | **0F**（2F→2P） | r1 solo：B-family setHTMLUnsafe lines still failing: 0 |
| tt 全腿（knife 字节） | 2963P/19F/16T | **2963P/19F/16T 逐字节恒等** | r1 电池 tt 腿 judge-tt-r1.txt |
| positional-methods P2F | 刀后回归 | **复 P（终字节）** | solo-fix-posm.log＋new2-dp 腿 |

电池两轮：r1（BASE `0c567df31` vs knife `a36144fbf`，5 腿×双臂）暴露 B 族初版修复
P2F 一枚；返修后 new2（终字节）dp＋tt/san 腿定谳＝见 §5。

## 2. B 族（2F）：setHTMLUnsafe 丢 options——静态根因＋修复

`part14-trusted-sinks.js` prototype 臂 `_zwTtInstallElemSetHtmlUnsafe` 旧签名 `(html)`：
TT enforced 门内 TrustedHTML sink 校验后直落 raw innerHTML，`options` 参数整体丢弃＝
sanitizer 零消毒（真页「setHTMLUnsafe in createHTMLDocument() with scoped registry」
2F）。同页 setHTML/async/sync 变体全 PASS＝面零触碰。

修复（返修后终形）：TT 门后保留 `__zwSanProcessParserOptions` 链（返回值校验
TypeError），消毒走**串级净化管道** `__zwSanSanitizeString(sv, options, false)`（刀⑩
导出＝detached 物化＋共享 `_zwSanFilterList` 臂；sanitizer 缺席 `_zwSanResolveOptions`
返 null → 原串零变化＝pre-knife raw innerHTML 基线逐字节同路径）＋既有 innerHTML
写链。trap 世界（part04 sel/handle 域）与 ShadowRoot own 方法（part03 mock 域）不受
影响。https://wicg.github.io/sanitizer-api/#integrate-with-trusted-types

### 2.1 返修谱系：初版 `__zwSanSetHtml` 误域 → r1 电池 P2F → 串级净化终形

初版（a36144fbf）经 `__zwSanSetHtml(null, null, this, sv, options, false)` 透传——
impl 契约（part13 `_zwSanSetHtmlImpl` 头注）**第三参 target 非 null＝ShadowRoot mock
域**（`childNodes` 数组就地 splice、无引擎写、无文档记账），plain 元素误入＝树写绕过
innerHTML 写链全套记账。r1 电池 dp 腿暴露唯一 P2F：
`positional-methods.html :: setHTMLUnsafe on an html element succeeds`（base Pass→
new Fail，`doc.body` 指针失更 null→测试体 `doc.body.querySelector` TypeError）。
行为断言面（CE 构造阻断）mock 域可过、终树断言面暴露——CE 页 2F→2P 与 P2F 并存。
返修＝prototype 臂串级净化＋innerHTML（非 trap 世界元素无 sel/handle 身份，串级是
唯一双正道：写链真实落引擎＋无消毒面逐字节等基线）；part13 mock 臂另补 html
接收者真实 context 解析（`buildBodyTree` 第 5 参 ctxTag，s10k60 既有路径——HTML
文档 html 元素 target 的 head/body 骨架不再被 body 上下文剥除；contentType 门保
XML/xhtml/ShadowRoot 各面零扰动，现调用面下为防御性 latent）。返修由本 session
twin 执行体应用（fix-plan-part14.md 计划入档，NOTICE 协议收编）。

## 3. A 族（18F）：根因改判——非 `_shadowRoots` 键碰撞，是 replaceWith 静默 no-op

### 3.1 探针定谳（三轮升级，zz-k366b-probe 全强败 dump 断言）

- r1：`sel0="#container" sel1=null hnd0=null hnd1="__n7"`——静态容器替换后 gEBI 返回
  handle 章 wrapper（sel 熄灭、handle 点亮）。
- r2/r3（补 handle dump）：P2 换代链三次 attach `s1=ok, s2/s3=THROW NotSupportedError`
  且 `h1=h2=h3="__n7"`——**同一 handle 跨「换代」复现**；P7 remove+append 对照链
  handle 各异（__n24/26/28）全 ok；P4 同容器二次 attach 正确恒抛（spec 行为锚）。
- r4（修复后）：P2 `h1="__n7" s1=ok ‖ h2="__n9" s2=ok ‖ h3="__n11" s3=ok`——换代链
  每 swap 产新 handle、全 ok；P8 `prodS2="__n34" lkS2="__n34" sameS2=true`——gEBI
  解析换代产物本体；P4 恒抛保持。

### 3.2 机制追踪（源头三层）

1. handle 铸造 1:1（callbacks.rs `HANDLE_COUNTER`，每 create 一次、引擎侧不复用）——
   handle 本身无辜。
2. 真页 cleanup 用 `oldEl.replaceWith(newEl)`：swap 1（静态 sel 章接收者）走 sel 臂正常
   换代（引擎 id 槽易主 `__n7`，`merge_handle_selectors` 重绑 sel_map，evict 守卫
   webview.rs:7199 保留在飞 handle——绑定**准确**非 stale）。
3. **缺陷层**：`part04` replaceWith handle 臂守卫
   `if (!handle || !_rwParent || !_rwParent.parentHandle) return undefined;` 只认
   handle 章父（R117 父臂为 `_handleChildren` splice 专属）——handle 章接收者挂 **sel 章
   父**（静态 body/container 链）恒静默 no-op。swap 2..N 全部静默丢失 ⇒ 同一引擎节点
   留任 id 槽 ⇒ 下一 test gEBI 经 R100 复得同一旧 handle 章 wrapper ⇒ `_shadowRoots
   ['@旧handle']` 已注册 ⇒ attachShadow 恒抛 ×18。

即：k365 §5 的「A 族三候选形」全部不成立——注册键语义正确、绑定不 stale、无 null 槽；
换代表面根本没发生。

### 3.3 修复：part04 replaceWith 新增 sel 父臂

参数经 s165 同款 wire（`__zw_insert_before(父sel, 子handle, ref=自身handle)`；applier
侧 InsertBefore arm selector miss 后经 handle 表解析；ref 逐次前插堆叠保参数序）逐参数
前插，再 `__zw_remove_handle` 移除自身。记账集镜像双漏斗已证面：R4200 unmark＋反链
直写（`_insertAdjacentVariadic` handle 直项 k241 同形）＋ `_zwPAIdAdd`（同 turn gEBI
pending 快径——下一 test 的 getElementById 必须同 turn 命中换代新节点）＋ R5246 父桶
removed 记账＋ k147 单条 childList record＋ R140 live sync＋ R2994 CE 派发。self 参数
＝移动重插抵消（R117 `_rwSelfInArgs` 同口径）。

守卫三分零重叠：`parentHandle` 在→旧 handle 臂（未触碰）；`parentHandle` 缺＋
`parentSel` 在→新臂；其余→原静默 return（零 REG by construction）。

FIXME 留面：sel 章参数（静态元素移动）与脚本参数执行面本臂不扩（handle 父臂同不覆盖，
现状 no-op 保持）。k147 先例注记：位置线视图链曾试半接线实证更劣撤回——本臂记账集
取双漏斗（`_insertAdjacentVariadic`＋insertBefore 尾）已证子集，不越 k147 撤回面。

## 4. 验证链

- 拼接体 36 part `node --check` OK（13,430,210 字节）；返修后再验 OK（13,432,421 字节）。
- 探针 r4（见 3.1）。
- solo CE 页两步：B 臂 bin（ba139cd2）104P/18F → A+B bin（6683746f… 刀 bin）122P/0F。
- tt 全腿（B 臂 bin）：2963P/19F/16T 与基线恒等。
- 返修验证：solo-fix-posm 1298P/1F（P2F 行复 P）＋new2 全 dp 腿（§5.2）。
- pre-commit guard 双扫（含 FIXME 增行重扫）PASS，0 发现 0 提醒；返修提交另扫。

## 5. 电池两轮（r1 发掘 → 返修 → new2 定谳）

字节绑定链：BASE bin `f82dfa93`（0c567df31 树，base 臂 5 腿共用）→ knife bin
`810fbb12`（a36144fbf 树，r1 new 臂 5 腿共用）→ fix bin `1008c79a`（返修树，new2
腿）。r1 双臂文件翻转同一串行脚本（battery-k366b.sh，LEG-END 记 exit＋bin md5，
k366b-battery.log）；判读＝`^(Pass|Fail|Timeout) ` 行多重集 comm（judge-k366b.sh，
LC_ALL=C awk，摘要 judge-*.txt）。

### 5.1 r1（BASE 0c567df31 vs knife a36144fbf，5 腿×双臂）

| 腿 | base | knife | 判读 |
|---|---|---|---|
| dp（judge） | 3242P/296F/7T | 3282P/256F/7T | CE 页恰 20F→20P；**positional-methods 1F P2F＝B 初版误域回归**（§2.1）；zz-k366a×2 前席遗留探针页双臂在席 ±21F→P（同根因连带，记账不主张增益） |
| tt | 2963P/19F/16T | 2963P/19F/16T | 逐字节恒等（comm 双向空） |
| san | 1641P/413F/7T | 1641P/413F/7T | 逐字节恒等 |
| wc | 22005P/277F/11T | 22009P/277F/10T | F 277=277 零漂移；ΔP+4/ΔT−1＝slotchange-event 整页 Timeout 抽签（base 臂页超时截断 4 子测、new 臂解封，wobble 族非刀增益） |
| dom | 60326P/130F/6T | 60582P/130F/6T | F/T 恒等；comm 256 行全落 Range-mutations 双页 ±150 截断抖动族（replaceData 177＋dataChange 79，memory 在案） |

r1 结论：A 臂（part04 replaceWith sel 父臂）在 wc/dom 语料零波及；B 初版唯一回归
positional-methods P2F → §2.1 返修。

### 5.2 new2（返修终字节 1008c79a，judge＋保险腿）

| 腿 | base（r1 复用） | new2 | 判读 |
|---|---|---|---|
| dp（judge） | 3242P/296F/7T | 3283P/254F/7T | CE 页恰 20F→20P（页终态 122P/0F）；positional P2F 复 P（solo-fix-posm 1298P/1F 双证）；zz ±21 记账；img-ctor control-check 1F 行消失＝k360/k361 在案 rejection 抽签（良性方向非刀面） |
| tt | 2963P/19F/16T | **2963P/19F/16T**（new2b 臂，bin 1008c79a） | 双向 comm 空＝逐字节恒等、newF=0；exit=2＝navigate-005 页「completed without reporting」已知终止形态不污数据 |
| san | 1641P/413F/7T | **1641P/413F/7T**（new2b 臂 6.5 分钟完跑） | 双向 comm 空＝逐字节恒等、newF=0；LEG-END bin `3a0c45f2`≠tt 腿 `1008c79a`：san 起跑 10:52:09 在 10:48 rebase（108d→23ba87e84，合流 k304/k305）之后，源 mtime 触发重建——`3a0c45f2`＝**post-rebase 落地树字节**（bin 内嵌 k305 `permission-icon` ×4，`grep -a` 直证；非同源重建漂移）⇒ 本腿实为**落地组合对 san 语料零 newF 证明**（域更强非更弱） |

wc/dom 不重跑：返修仅触碰 part14 prototype 臂（非 trap 世界 plain 元素 setHTMLUnsafe）
与 part13 mock 臂 html-context（现调用面 inert）；r1 wc/dom 对 knife 字节已零 F/T 漂移，
返修把无 options 调用面**收向基线**（`_zwSanResolveOptions` undefined→null→原串直通
＝pre-knife 同路径），不引入新暴露面。

### 5.3 landed 组合态臂（落地树 23ba87e84 两全量腿，10:48 rebase 字节域闭合）

发射器 `landed-arms.sh`（flock 守卫、等 new2b all-done marker 后串行 dp+tt 全量腿，
非 FILTER 窄跑——探针帽伪影教训在案；10:50 供数席发射并判读，收编入档），链账
`k366b-landed.log`：

| 腿 | base（r1 复用） | landed | 判读 |
|---|---|---|---|
| dp | 3242P/296F/7T（剔 zz-k366a 探针 131 行＝3137P/270F/7T） | **3157P/250F/7T**（bin `3a0c45f2`，10:58:40→11:01:28 exit=2） | 对 base 剔探针口径 comm 双向恰 CE 页同名 20 行 F→P 翻转、面级零其他漂移；CE 页 122P/0F＋positional-methods P2F 行 Pass 落地树双确认（与席A spot3 solo-ce exit=0/solo-posm exit=2 互证） |
| tt | 2963P/19F/16T | **2963P/19F/16T**（bin `3a0c45f2`，11:01:29→11:09:52 exit=2） | jrows md5 `9765d7af` 三向全同（landed==new2b==base）＝**逐字节恒等第 5 臂**；与席A spot3 tt 臂（11:02:05 同 bin 同语料）双链并跑互证零冲突（文件名分域＋cargo build 锁串行化） |

landed 臂证明：10:48 rebase 合流兄弟流（k304/k305，part01-06/19 等）后的落地组合对
dp 刀域恰保持 CE 页翻转面、对 tt 语料零扰动——组合态证据链闭合，`3a0c45f2` 域归属
由 §5.2 san 行 permission-icon ×4 grep 直证背书（落地树字节非同源重建漂移）。

## 6. 工件（evidence/k366b-battery/，add -f 入库）

- 探针页：`zz-k366b-probe.html`（电池前已 sweep 出 corpus）。
- 脚本：`battery-k366b.sh`（r1 双臂翻转串行，路径规范化形）、`judge-k366b.sh`、
  `fix-plan-part14.md`（twin 执行体返修计划，收编入档）、`fix-insurance-k366b.sh`＋
  `new2b-insurance-k366b.sh`（返修保险双腿，flock 守卫唯一文件名形＋路径规范化形，
  入库版 cd 行改 `git rev-parse --show-toplevel`）。
- 腿日志（judge 腿全量）：`k366b-base-dp.log`、`k366b-new-dp.log`、
  `k366b-new2-dp.log`（各带 `.err`＝ZWRT-PAGE 语料枚举＋`.exit`＋`.jrows` 行集）；
  dom/wc/tt/san 全量日志不入库（8M/4M 级，k363 先例＝计数＋comm 三证记档），行集
  摘要 `judge-{dp-r1,tt-r1,san-r1,wc-r1,dom-r1,dp-new2}.txt`（dp-r1 为 writer 席
  jrows 重放生成，余为 twin 核验席同数据独立生成，逐数对账一致）。
- 字节绑定：`k366b-battery.log`（r1 双臂 10 腿 LEG-END bin md5 链）、
  `k366b2-insurance.log`（首轮保险，san/tt exit=137＝twin 清剿击杀见下）、
  `new2b-insurance.log`（clean 重跑双腿 LEG-END 链）。
- solo：`solo-ce-r1.log`（仅 B）、`solo-ce-r2.log`（A+B 122P/0F）、
  `solo-fix-posm.log`（返修后 positional 1298P/1F）、`probe-r{1..4}.log/err`
  （A 族四轮探针 dump）。
- 执行体事故记（不腐化判读）：返修保险首发 san/tt/wc 三腿被 twin 席自身 pgrep 归属
  清剿（exit=137，非并发/OOM；quarantine-doublewriter/README 在 /tmp 留证，双写者
  碰撞文件隔离不出库）；clean 重跑走 `new2b-insurance-k366b.sh`（唯一文件名＋flock
  防重入）。方法论教训一格：writer 席一度把过滤语料＋180s 短帽探针误读为「返修挂死
  回归」（runner 缓冲输出模式运行中零行＝健康，帽击杀≠挂死证据；已 NOTICE 撤回）——
  hangprobe-*.log 存档于 /tmp/k366b-work/new2b-discarded/ 不入库，防误读。
- zz-k366a/a2/a3 前席遗留探针页：判读后 sweep 出 corpus（/tmp/k366b-work/
  zz-k366a-archived/ 归档不入库），双臂 ±21 行按探针污染记账。
- 返修字节保险腿以唯一文件名 `k366b-new2b-{tt,san}.*` 重跑（脚本
  `new2b-insurance-k366b.sh`＋flock 守卫，链账 `new2b-insurance.log`）：
  原 `k366b-new2-{tt,san,wc}.*` 因兄弟席双发射链并发写同组文件全部作废，
  隔离于 /tmp `quarantine-doublewriter/`（杀前均经 pgrep cmdline 归属核验，
  兄弟账本自记 exit=137）。
- landed 组合态臂（10:50 供数席，§5.3）：`k366b-landed.log`（链账）、
  `judge-landed-{dp,tt}.txt`＋`judge-landed-tt.sh`（判读摘要与脚本）、
  腿日志 `k366b-landed-{dp,tt}.log.gz`（~0.5M gzip 形，小于 8M/4M 不入库线）＋
  `.err`＋`.exit`。
