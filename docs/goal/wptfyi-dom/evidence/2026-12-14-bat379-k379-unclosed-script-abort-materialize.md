# bat379 / 刀k379：abort 持留形补冲刷——未闭 script 入树＋already-started 印（D7 收口）

日期：2026-12-14　分支：main　NEW bin md5 `a879a2a4145fa5a37a67effd756c274f`
（旧 bin `6da87aae` → 本刀码面唯一改动 `part15-positional.js` abort 臂 +31/−8；判读时树含兄弟席 k373d 在飞 WIP `part05.js`——混合域按页族归因）

## 目标

blocking-script 残 6F（k377 收账挂账）勘形＋可收口簇落刀。六案：mutations-insertion-order／inline-write-own-stream／unclosed-script-already-started／stylesheets-not-block／document.write／realm-displacement-crash（B 案）。

## 勘形（六轮探针 zz-k379-probe{,2,3,4,5,6}，判读后已 sweep）

- **P3/P4（probe1）**：abort 后 placeholder innerHTML 空＝未闭 script 元素全弃；
  iframe 内流 inline script 物化但不执行（targetHtml 有 script 无 events）。
- **P1b/P2b/P5（probe2）**：子测 1/D3 全序复刻（前置四子测＋忠实 D2→D3）**孤立项全绿**——真页失败依赖运行中状态；主文档 pending stylesheet 不卡流 inline（stylesheet 门排除，P5 ranImmediately=true）。
- **probe3（整页复制＋埋点）**：子测 1 **innerHTML 序列全对**（5 子正确序）但
  `children` 集合返 7（尾 3 个空 id）＝查询面 stale 非 DOM 序错；D3 的 qSA
  捡到已删 "before"（活 wrapper，outerHTML 可渲染）；D7 html 空复核。
- **probe5**：T1 plain-DOM replaceChildren 全净（0/0/0）＝replaceChildren 无辜；
  T4 复刻：`children=2`（[p2,script2]＝resume 后半）/`qSA=3`（[p1,script1,from-script]＝前半）/`childNodes=5`（全集）——**双源枚举分裂**。
- **probe6（拓扑身份）**：sameObj=true（脚本内 gEBI 同对象）、脚本刻双面一致
  （inScript 3/3）、`qsaP1===cn0` true（无双 wrapper）、outerHTML 全序 5 对——
  分裂出现在 resume：qSA 集合＝脚本刻快照、children＝resume 产物半、childNodes
  ＝并集。pending/base cache 共凝域（`_zwChildBaseCache`＋`_zwOverlayPendingChildNodes`
  ＋`_zwChildrenCollCache` 失效链）。
- **兄弟席交汇**：本席勘形进行中，兄弟席 k373d（part05.js WIP，独立 clone 席）
  同步在刀同页同子测（children 幽灵条目门，注释引 bs 页「7 vs 5」根因＋探针
  v6/v7 定谳）——两席独立勘形收敛同根，刀面不相交（part15 abort 臂 vs part05
  集合并入门），按 [[knife-multistream-samefile-collision-protocol]] hunk 域
  不相交可先后落库。

## 刀面（part15 一 hunk：abort 臂 +31/−8）

D7 根因：k358 持留门（`_p15Flush` cut=openRt）把未闭 `<script` span 整段滞留
`st.buffer`（`cut<=0` return）——feed 从未发生、session 未建、`popEofSet` 永不
置位，刀k369 abort 臂条件（`stateS.popEofSet`）对该写形恒假→残余静默弃。

修复：abort 臂补**持留形 close 式冲刷**——残余 buffer 命中两种 hold 形（未闭
`<script`：`lastIndexOf('<script')` 后无 `</script>`；开标签未完：末 `<` 后无
`>`）且非 blocked/parsing 时，`_p15Flush(st, true)` 吃整 buffer→session EOF
终轮→`popEof` 册→noExec 物化（同 D5 close 残余机制：入树＋already-started 印
＋零执行）。hold 切点定义域内无完整顶层元素＝D6「尾段不落位」零回退；
popEofSet 在席案保持原 stash 守卫语义（混合形不物化）。

## 判读

**solo（bin a879a2a4）**：
- bs 24P/6F → **25P/5F**：GONE＝「Abort with an unclosed \<script\> marks it
  already started」（D7 翻绿，residual 5F＝mutations/D3/stylesheets/doc.write/B
  案——mutations 归兄弟席 k373d 刀面）。
- stream-html-unsafe 16P/2F：F 集两案名与锚（k372b）逐字恒等＝零漂移。
- stream-html-abort-unblocks{,-defer} P=0：`must run from <head>` 页级环境断
  言（declared tests: 0）——锚电池同形两案＝既有形非本刀回归。
- insertion-logic 149P/4F：与 k377 solo 恒等（残面 k354 挂账族）。

**dp 全腿电池**：发射中——launcher pid 970495（test-guard pid 970515，`--per-proc-mem 6 --total-mem 12 --time-limit 5400`），bin `c91a56ac`（10:37:02 构建＝part15 本刀 blob `236a8403`＋part05 k373d 在飞 WIP 混合域），head `d77503c35`，start 10:56:59。判读 vs `/tmp/k372b-dp-full.log` 锚（89 页）：zz-* 双侧剔除（兄弟席 zz-k373b/c/d 三页留置）、P2F=0 门、F/T/Timeout 集全 comm（[[wptfail-prefix-blind-to-wholesale-timeout]]）；页族归因——#1 mutations 翻绿归 k373d WIP 字节、#3 unclosed-script 翻绿归本刀，预期电池 bs 26P/4F（双方刀合成形，兄弟席 c91a56ac solo 已证）。

## 落库纪事（孪生席索引竞态）

- `bbed10e66`：错标提交——本席 `git add part15` 后、无 pathspec commit 前，兄弟席索引重写（reset＋add 其 13 件 k373d-verify 证据）把本席暂存踢出索引，该 commit 吞入对方证据文件而缺本刀 part15。内容无害（对方本就待提交的证据），标签失真。
- `d77503c35`：本刀正身——`git commit <pathspec>` 竞态免疫形直取工作树字节，提交前 `git hash-object` 校验 blob=`236a8403`（guard 扫描对象恒等，判定有效）。1 文件 +29/−6。
- 同窗兄弟席 part05 +74 WIP 被其席位自行收走（10:50-10:56 窗内工作树转净）；bin c91a56ac 内嵌 part05 字节仍在电池域内，#1 分账不受影响。
- 防再犯：双席同 clone 期 commit 一律 pathspec 直提（[[sibling-staging-race-at-commit]] 反向形态：对方 reset 吞我暂存＋我无 pathspec 吞对方文件）。

## 挂账

- **stale 查询族（子测 1＋D3）**：pending/base cache 共凝——resume 物化后
  children/qSA/childNodes 三面分裂（probe5/6 实证全集）。兄弟席 k373d 在刀
  （children 幽灵条目门）；D3 面（qSA 捡已删节点）本席探针证据完整移交。
- **iframe realm 族（stylesheets/doc.write/B 案）**：P4 targetHtml 有 script
  无 events＝iframe 内流脚本不执行；F7-extdone 超时（data: 外链未执行）同族；
  B 案跨 realm 收养 k377 挂账续。主文档 stylesheet 门已排除（P5）。
- trickle hold 睡 JS 线程 off-thread 化（k370 挂账续）。

## 判读结果（dp 电池完跑补记，2026-12-14 11:13）

10:56:59 发射单跑 11:03:40 完跑（/tmp/zwbat-1214-a.log，91 ZWRT-PAGE＝88 正式
＋zz-k373b/c/d 三页剔）。净 **3231P/236F/2T** vs k372b 锚 3224P/243F/2T＝
+7P/−7F、NEW-F=0、Timeout 多重集恒等（2=2）、正式页集 88=88 comm 空。预期
兑现：bs 页 F=4 与 solo 26P/4F 一致（#1 mutations 归 k373d、#3 unclosed 归
本刀）；GONE-F 7 案全账＝k378 已计 5＋本轮 2，对 k378 基线 3229P/238F/2T 算术
闭合 +2P/−2F＝计分 domparsing +2。详录：[k373d-verify/VERDICT.md](k373d-verify/VERDICT.md)
（k373d-bat-dp-full.log.gz＋k373d-bat-gone-f.txt）。
