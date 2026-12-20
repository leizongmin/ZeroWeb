# k373b displacement 族勘形收口判读（2026-12-14）

## 撞刀收敛定谳

k373b 认领 displacement 族勘形＋修复（NOTICE /tmp/k373b-claim-notice.txt）。勘形完成时发现
CSS 流兄弟席 k377 已在同一域落刀修复（part15-positional.js 工作树 hunk「刀k377：子锚/前插/
嵌入位物化产物身份补盖（identity-first，先于落位 wire）」）——**根因修复归 k377**，k373b
独立勘形结论与之互证；k373b 探针 hunk（kick 块内补章＋R4004 回填）经归因验证为纯 no-op
（兄弟章 placeNodeS 前先至 → k373b gate 恒 false），已撤，**无代码提交**。

## 根因链（k373b 探针独立勘形，与 k377 p4a 互证）

- bs 页 stream-html-parser-blocking-script.html displacement 族 2F（#7 close rejects
  HierarchyRequestError / #8 displacing ref_node after detaching realm）残红根因：
  **before/after/replaceWith 形物化 script 无 `__zwHandle`/`__zwSelector`** → k369 kick
  发生（gate 有章）但 part03 `_zwPrepareSrcScriptGate` 首行身份门
  （`handle==null && selector==null`）**同步 bail** → fetch 永不发起、cb 同拍回 →
  blocked 秒清 → drain 续行 → inline 移 ref → close 3ms 拒 HierarchyRequestError、
  slow 永不执行。
- 分域证据（probe3，bin 6e85d2d7 修复前）：Arm B（before 流）
  `events:[], hVal:"undefined", settleMs:3, cnt0/1/AtClose/End 全 0`；Arm F（占位形
  streamHTMLUnsafe 同 chunk 对照）`events:["slow","control-F"], hVal:"__n34",
  cnt1:1, settleMs:513`——appendChild 入口臂 R368 盖章（part04:11058）vs insertBefore
  无身份本地臂（part04:13941 registry splice＋反链，零宿主 wire 不盖章）＝分域根。
- 修复效果（probe14，bin d89d4165＝k377-only）：Arm B 翻转
  `events:["slow"], h:"__n20", ran:true, cnt1:1→cntEnd:0, settleMs:513,
  closeOut:"rejected:HierarchyRequestError"`（spec 正常语义：slow 执行→drain→inline
  移 ref→anchor 死 reject）；Arm F 恒等；probe4（bin 38ae6bed＝k377+k373b no-op hunk）
  与 probe14 逐字节同值＝两 bin 行为等价、k373b hunk no-op 行为面证明。

## O 臂第三域发现（未修，挂账）

Arm O（probe13/14，bs #7 精确形态复刻：**页面静态 placeholder div＋`document.getElementById`
取 ref**）复现 battery #7 红形：`closeOut:"resolved"`＋`afterIn:true`，决定性物证
`refHType:"undefined"、refSelType:"undefined"`——**gebi 返回流 ref 为无身份 plain proxy**
（part06:8924 gebi 命中 R5001 `_zwPendingAddedById` pending 产物；part06:7820 注释
「getElementById 形态 proxy 无 __zwSelector」既有设计语义）。其 remove 臂无树身份 no-op
→ 树内真 span 未移 → anchor 判定活 → close resolve ＋ #after-removal 入树断言红。
**#7 close-reject 半边与 #8 battery 域缺口在此域**（slow-execution 半边已被 k377 修复
覆盖：O 臂 events:["slow"] ✓）。G 臂（createElement 容器＋gebi ref）remove 生效
（refWasRemoved:true、close reject）＝两语境 gebi 返回形态分域。挂账：gebi pending 产物
remove/树身份域独立勘形修复。

## 次要待勘

- probe13 G 臂 `events:["defer","slow"]`——defer 在 close reject 场景执行（spec 期望
  不执行；前轮 G 臂无 defer）——O 臂同页前史污染或 deferQueue 跨流泄漏嫌疑，未定谳。
- bs 页其余 5F（#1 mutations order 数组多 2 空串 / #2 inline self-write 多 "before" /
  #3 abort unclosed / #4 F5 stylesheet 阻塞 / #5 F7 document.write timeout）——k372b
  锚既存红，非本刀域。

## 电池判读

- **dp 电池零回归**：bin 38ae6bed（k377+h373b no-op）全 domparsing 语料
  3224P/243F/2T/88 页（剔 zz-* 探针页），vs k372b 锚（bat372b-dp-full 剔探针）
  **P/F/T 三集键级多重集零 diff**（P2F 空）。判读 bin=38ae6bed；盘上终 bin d89d4165
  （k373b hunk 撤除后）经 probe14 三臂（B/F/O）逐字节同值行为等价证。基线提取
  k372b-dp-base-extract.log；在飞腿 k373b-dp-r1.log。
- **bs 页 8F→8F 恒等**（bat373b-bs-solo.log）——battery 判据域 #6 prepend/#7/#8 残红
  如实记（#6 prepend＝bs 前序语境缺口，探针 J/I 臂三循环+blocked write 全量复刻全绿，
  分域未定；#7/#8＝第三域）。
- dom 保险腿未跑（无代码提交，dp 恒等已足）。

## 探针页

zz-k373b-disp.html（wpt-data gitignored 不入库）：A-P 12 臂
（A=#7 verbatim＋abort+write / B=close-only 时序版 / C=close+abort / D=close+write /
E=#8 verbatim / F=streamHTMLUnsafe 对照 / G=#7 电池复刻 gebi / H=连续双跑 /
I=#6 prepend 全量 / J=#6 三方法循环 / M=#1 abort 复刻 / N=静态容器+querySelector /
O=静态 placeholder+gebi ref＝battery 形态复刻 / P=D6 displacedRef 复刻）。
电池判读时 zz-* 页剔除纪律承（两席探针页均在飞语料内）。
