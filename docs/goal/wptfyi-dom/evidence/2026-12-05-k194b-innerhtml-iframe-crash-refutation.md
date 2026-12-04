# k194-b 翻案 · innerHTML 含 iframe「进程级静默崩溃」＝误诊——真根因＝corpus skip 规则滤空探针页＋空用例集静默 exit(1) 零输出

日期：2026-12-05。判读 bin：终版 `b2de5c827e2539accee67cfac1a83a96`（fmt/clippy 零告警）；翻案探针首建 bin `d9e4d8f5…`（k194 终版，同形）。锚：/tmp/k194b-*.log、/tmp/k194b-battery-main.log。

## 1 · 判决

刀194 §5 挂账的「innerHTML 赋值含 iframe 标签＝runner 进程级静默崩溃（零字节 RC=1）」**不成立**。innerHTML 片段解析/物化管线无任何崩溃——主/子文档两面对照探针真实执行均正常完成（setter 返回、元素物化、tagName=IFRAME）。「零字节 RC=1」的真形态＝**runner corpus skip 规则把探针页静默滤空后，空用例集走 `std::process::exit(1)` 且零行输出**＝进程存活、正常退出，只是页面从未被执行。

## 2 · 根因链（三重验证）

1. **skip 规则本体**：`webidl_case_skipped`（tests/wpt-runner/src/testharness.rs）按内容筛减含 `source.contains("<iframe")` 的页（current-realm/has-instance 跨 realm iframe 面，webidl 语料运行面双保险）。刀194 三臂探针（iso-b/c 及 mat-D3）JS 源码里内联字面 `<iframe …>` 串——**页面被静默滤掉，从未执行**；iso-a（div 对照）源码无该字面串→正常执行→throw-dump 全文在案。
2. **同页 A/B 定谳**（zz-k194b-skipcheck，判读后已删）：同一页面仅差注释里 `<iframe>` 字样——无字面串→`Pass … rc=0`；有字面串→**零字节 rc=1**。skip 因果单一变量闭合。
3. **空集退出路径**：`run_observers_cmd` / `cmd_testharness_dom` 等 **26 个 corpus 命令**共享 `if failed || cases.is_empty() { std::process::exit(1); }`——空集（含 filter 子串打错）→ exit(1)，stdout/stderr 均无任何行。「有用例非 Pass 或用例集为空 → 1」在注释里声明过，但零输出形态与进程崩溃不可区分（test-guard 把子进程信号死也映射 rc=1，两条路径在 rc 上同形）。
4. **真实行为面**（探针源码拼接绕开字面匹配，zz-k194b-real/subdoc，判读后已删）：
   - 主文档：`document.body.innerHTML = '<iframe id=f1 name=n1></iframe>'` → `setter-ok el=found tag=IFRAME cw=null`（/tmp/k194b-real2.log）。
   - 子文档：`doc2.body.innerHTML = 同形` → `subdoc-innerhtml-ok el2=found tag=IFRAME cw2=null`（/tmp/k194b-subdoc.log）。
   - HEAD 基线同形复现（刀194 §5 b 臂）＝skip 规则与空集退出在 HEAD 即有——「先在」结论方向对、定性反：先在的是**静默滤空**，不是崩溃。

## 3 · 判读陷阱归档（防重蹈）

- 「零字节 rc=1」不唯一指向进程死亡：**空用例集 exit(1) 同形**。solo 探针零输出时先核对 skip/filter 规则是否吃掉页面（探针页含 `<iframe`/`.headers`/manual 等字样均可能被各 corpus skip 规则静默滤掉），再归因崩溃。probe 页源码里连注释出现该字面串都会触发（本轮 first real 探针即死于自己的注释字样，/tmp/k194b-real.log）。
- 「语料在册页均走初载所以不受累」的推断维持成立，但机制订正：webidl 语料**根本不含**含 iframe 标记的页（skip 规则滤掉）——「不受累」是「不进运行面」而非「初载路径免疫」。

## 4 · 残面记录（unpinned FIXME，不入刀）

子文档 innerHTML 物化的孙代 iframe `contentWindow=null`（zz-k194b-hook：`hook=function isConn=false protoCW=same protoDesc=accessor own=yes cw2=null ctl=obj`）——k194 物化钩在场且原型 k122 accessor 在案，但 shim `isConnected` 对子文档元素返 false（连接态语义未覆盖子文档）→ 钩第三门「未插入树」误判；且元素带 own `contentWindow` 槽（源头未溯）。**无语料钉面**：webidl 语料 skip 规则滤掉全部含 iframe 页；wnp 钉面走 createElement+append（k194 已修已过）。挂账待真实钉面出现再评估。

## 5 · 落地面（本刀唯一代码变化）

tests/wpt-runner/src/main.rs：新增 `exit_on_failed_or_empty` helper——空用例集先 `eprintln!("testharness: 0 cases matched after filter/skip rules (empty set, not a crash)")` 再 exit(1)；26 个 corpus 命令统一退出点改走 helper。stderr-only，不改 stdout 契约与退出码。验证：skipguard solo（源码含字面 iframe 串）rc=1 且 stderr 提示在案（/tmp/k194b-skipguard.log）；normal solo Pass rc=0 不变。

## 6 · 验证电池

launch 2（23:27:34Z，bin `b2de5c82` 四照会，SRC-FREEZE `918560b0`）：webidl＋dom＋units 三腿，对 k194 终版腿日志 multiset 判读（webidl 对 /tmp/k194r-leg-webidl.log、dom 对 /tmp/k194v2-leg-dom.log、units 对 330P/0F/76I 锚）。首射 abort 注记：clippy needless-borrow 修在发射后入树，叶先 -9 停链重建终版 bin 重发射（判读绑终版字节）。
