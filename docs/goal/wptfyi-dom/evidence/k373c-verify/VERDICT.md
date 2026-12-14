# k373c gebi pending 产物 plain proxy 域勘形收口判读（2026-12-14）

## 撞刀收敛定谳

k373c 认领 k373b O 臂第三域挂账（gebi pending 产物 plain proxy remove/树身份域，
NOTICE /tmp/k373c-claim-notice.txt）。勘形进行中发现 CSS 流兄弟席 k377 提交版
（9d6a7e56c「流锚位移同步真源——视图成员基线门＋物化 SCRIPT 身份补章」，amend
并入 docs、engine 零 diff）直接覆盖本域：
锚位移判定改为容器 childNodes 同步视图成员身份扫描（`kids[vi] === refS`）＋创建时
基线门，**不依赖 `__zwSelector`/`__zwHandle` 章**——gebi pending plain proxy（双章
全缺形）在视图基线→离席即判死。**k373c 无代码提交**，探针独立互证。

## 判读证据链（判读 bin 6da87aae = k377 提交版 9d6a7e56c + k378 工作树字节）

- **k373b-disp O 臂红形翻绿**（k373c-bdisp.log）：k373b VERDICT 红形
  `closeOut:"resolved"＋afterIn:true` → 现
  `closeOut:"rejected:HierarchyRequestError"＋afterIn:false＋events:["slow"]＋settleMs:518`
  ＝ battery #7 判据全绿；`refHType:"undefined"、refSelType:"undefined"` 不变
  ＝ gebi 仍返 plain proxy、修复面在锚判定不在身份铸造。
- **bs 页 8F→5F**（k373c-bs7.log，31 子测 26P/5F）：#7 close-reject ＋ #8
  displacing ref_node ＋ #6 prepend 三域全 Pass；残 5F＝#1 mutations order /
  #2 inline self-write / #3 abort unclosed / #4 stylesheet 阻塞 / #5 document.write
  ＝ k372b 锚既存红恒。k377 提交信息自记 8F→6F（子测 A＋F6 两绿）＋零 NEW；
  #8 属锚位移判定面直接受益者（兄弟计数缺记，实测为准）。
- **探针 v2 静态容器四臂**（k373c-probe3.log，bin 0ea26237 前身）：S1 verbatim
  （battery 精确形态）绿（rejected＋afterIn:false＋refQsa:false＋gebiAgain:null）；
  S3 显式 removeChild 绿；S5 drain 后建流绿（refPn:null＝新代有身份 proxy 老机制）；
  S2 页面变量 remove **no-op 铁证**（postPn:"DIV"、phKids:4、hostSpan:true）但判据仍绿。
- 探针 v1 createElement 容器五臂（k373c-probe1.log）＝G 臂域全绿恒。

## S2 矛盾机制解（同 turn 形换代掉视图判死）

S1/S2/O 臂同形：**同 turn innerHTML→gebi→stream**——gebi 命中 R5001 pending 产物
plain proxy（旧代 facade）。SetInnerHtml 在流 blocked 窗内 apply 换代，容器同步视图
重建为新一代成员；旧 plain proxy `kids[vi] === refS` 身份比较 fail **掉出视图** →
k377 成员扫描判死 → close reject ＋ after 物化拦（afterIn:false）。**判死不看
remove 真假**：S1 的 inline 二次 gebi 拿到新代 sel proxy 真移除（宿主树 span 真没了），
S2 的页面变量 remove no-op（span 还在）——判据面（close reject＋after-removal 不在
placeholder）两者同绿。battery #7 verbatim 用 inline 二次 gebi＝S1 形，判据域不受
S2 形影响。误伤面评估：stream-insertion-logic 149P/4F 恒（k377 提交信息自证）＝
主位移语料零误伤；真实页面 ref 掉视图恒伴随换代，页面 remove 会重新 gebi 拿新 proxy。

## 收口清单

- k373c 挂账两大缺口（bs #7 close-reject 半边＋#8 battery 域）＝ k377 提交版覆盖，
  勘形互证入册，无代码提交。
- 残 5F 归 k372b 锚既存红（k373b VERDICT「次要待勘」承续），非本刀域。
- 探针页 zz-k373c-gebi.html / zz-k373b-disp.html 均 gitignored 不入库；
  判读时 zz-* 剔除纪律承。
