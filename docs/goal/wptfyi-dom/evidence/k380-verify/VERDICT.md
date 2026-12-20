# k380 元素面 qSA/qS handle 形 removed 剔除补兜底判读收账（2026-12-14）

## 定谳

bs 页 D3「Inline script writing to its own stream appends after the remainder
of the current chunk」真因＝**元素面 qSA/qS 的 R310 同桶过滤器对 handle 形
removed 条目漏收**——流物化产物是 R368 盖章 plain 子（k372b 定谳，`__zwSelector`
恒 null），旧收集只收 `__zwSelector` → 同容器同 turn replaceChildren 后 host
快照（apply 未落仍含 before）漏剔，qSA 多捡已删 `#before`。

zz-k380-d3c 探针四证（bin c91a56ac 勘形域）：

```
C0[qsa=["before"] docQsa=[] qS=before protoOwn=1 ghost{sel=null hd=__n36 phContains=0}]
```

- ghost＝handle 形（`__zwSelector=null`、`__zwHandle=__n36`、live 树不含、
  `ph.contains=0`）＝k372b plain 子形态实锤
- doc 面 qSA 干净（slice45 `_zwHitPendingRemoved` 的 `__zw_handle_for_selector`
  反查兜底工作）→ 反查方向可用性实证
- 元素面 qSA＋qS 双漏（R310 只收 `__zwSelector`）；children/cn/outerHTML/gEBI
  全净（k373d R333 门域已修，不涉本刀）

## 修复（part04.js 两臂齐改，blob 3d6b37bfa，+31/−3）

- qSA 臂（R310 收集剔除，~17258）：removed 子树收集时 `__zwSelector` 缺席且
  带 `__zwHandle` 的条目单列 `_r310rmH` handle 集；host 命中 sel 先反查
  `__zw_handle_for_selector` 再核对 handle 集（slice45 同向）。桥缺席（engine
  纯测试环境）回落纯 sel 集零变化。
- qS 臂（R310 比较，~16732）：hit sel 反查 handle 后对 handle 形条目核对，
  同向同兜底。两臂齐改（k373d 单臂教训：平行臂须同修）。
- 真 pending 保真：过滤只剔除 host 命中、从不新增结果；同桶局部集（不消费
  全局表，table-deleteRow stale 契约不破坏）；k377 章孤儿域双不命中。

## 判读 bin 链

| bin | 字节域 | 结果 |
|-----|--------|------|
| c91a56ac | k373d+k379 落库版（勘形域） | bs 25P/5F，D3 红，d3c 四证 |
| 62fc36bd | ＋本刀 part04 两臂 | **bs 26P/3F＝D3 翻绿**，d3c 探针 11P 全绿 |

## 验证（bin 62fc36bd，11:37 fresh 构建）

- d3c 探针 solo：**11P 全绿**（d3-logged 断言 qsa=["first","rest-of-chunk",
  "nested"] 逐位一致）
- bs solo：**26P/3F**（D3 Pass；残 3F＝#4 stylesheet／#5 document.write
  timed out／#8 displacing ref_node timed out＝既有挂账族）
- stream-html-reentrancy solo：**18P/3F**（残 3F＝锚既存 abort 族红）
- stream-insertion-logic solo：**149P/4F**（k377 基线逐位恒等，残 4F＝k354
  挂账族）＝零回归
- stream-html-unsafe solo：**16P/2F**（F 集与锚逐字恒等）＝零回归

## dp 电池对账（launcher pid 1054347，11:37:30 发射 11:43 完跑）

log /tmp/zwbat-1214-b.log；净剔 zz（6 探针页双侧剔：zz-k373b/c/d＋
zz-k380-d3{,b,c}）：**3246P/221F/2T**。

- vs k372b 锚 3224P/243F/2T＝+22P/−22F（累计含 k378 5 案＋k373d/k379 2 案）
- vs c91a56ac 前电池 3231P/236F/2T＝**+15P/−15F＝本刀净贡献**：
  bs D3 ×1＋reentrancy ×14（「inline 自写」同族全翻绿——write()/close()/
  abort() from streamed inline script 族）
- 门：NEW-F=0、Pass-GONE=0、Timeout 多重集 2=2 恒等、正式页集 88=88
  comm 空、orphan=0
- 计分：**domparsing +15**（bs D3 +1、reentrancy +14，全落计分目录）
- 证据：k380-bat-dp-full.log.gz（531KB 原始 log 压缩）＋k380-gone-f.txt
  （15 案）＋k380-new-f.txt（空＝门证）

## dom 全量腿对账（launcher pid 1055851，11:44 发射 ~12:02 完跑）

log /tmp/zwdom-1214-k380.log，464 页（vs /tmp/k378-dom-full.log 锚 464 页）：

- **页集 464=464 comm 空**（双侧 orphans 形＝dom 腿无 ZWRT-PAGE 调度行，页键
  以判定行为准，两 log 同形对账）
- **F 多重集 130=130 逐字恒等**：GONE-F=0、NEW-F=0＝主门零回归（本刀面
  qSA/qS 被 dom/nodes/ParentNode-querySelector* 页族重度行使，F 集不动）
- T：6→7，+1T＝`dom/interface-objects.html` 整页 Timeout＝**既有 wobble 族
  非 REG**（A/B 交织 6 臂定谳：旧 bin c91a56ac 2/6 T、新 bin 62fc36bd 4/6 T，
  双 bin 都复现、时间窗相关双峰；Timeout 形 23 子测全 Pass＝wobble 签名；
  [[dom-interface-objects-wholesale-timeout-wobble]] 记忆「solo 必不复现」
  条款已失效——现 solo 可复现，两 bin 无判别力）
- P：+201 全落 Range-mutations 双页已知 ±150 抖动带（dataChange +106／
  replaceData +95）＝[[dom-leg-perfile-judging-baseline]] 已知噪声域
- 计分不受影响：dom 腿为宽回归网，计分口径仍以 dp 电池 +15 为准

## 并发席协同（zeroweb-3-88 respawn 席）

- 11:43-11:44 冒现非本席命名判读工件（消费本席电池 log 的过滤抽取）与
  /tmp/k380-solo-*.log；本席落 claim notice（/tmp/k380-claim-notice.txt）＋
  双 SendMessage 声明归属。
- 孪生席回执让位：自停其冗余 dom 腿（三 pid kill -9，cmdline 核对后精确杀），
  其 /tmp/zwbat-1214-dom.log 0 字节遗留不判读；独立判读门数字与本席一致
  （+15P/−15F、NEW-F=0、T 2=2）；commit/push/master 收口让与本席；
  part04.js 其 11:47 暂存态 blob 3d6b37bfa（本席 `git rev-parse :path` 与
  `git hash-object` 双侧核同＝字节恒等，guard 扫描其侧 PASS 0 发现）。
- 其 solo 复核（reentrancy 18P/22F／pbs 27P/3F）于并发腿高峰期运行＝墙钟
  争抢污染域，不采信不记档；本席 solo（contention 前窗）与电池交叉一致为准。
- 判读工件归属：k380-verify/ 下 k380-bat-dp-full.log.gz、k380-dom-judge-mine.txt、
  k380-judge-vs-{prev,anchor}.txt、k380-solo-{pbs,reentrancy}.log、VERDICT.md
  为本席产出；k380-{bat-dp,net}-verdicts.txt、k380-{fset,tset,gone-f,new-f,
  ppage}.txt、k380-dom-{ft,gone-ft,new-ft,ppage,tset}.txt、
  k373d-{anchor,net}-verdicts.txt、k373d-{fset,tset,ppage}.txt 为孪生席产出
  （内容消费本席电池/dom log，交叉验证对账用——其 dom gone-ft 空＋new-ft
  interface-objects T 与本席判读一致，随本提交一并收编）。
