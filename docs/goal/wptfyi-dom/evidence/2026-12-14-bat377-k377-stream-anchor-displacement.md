# bat377 / 刀k377：流锚位移同步真源——视图成员基线门＋物化 SCRIPT 身份补章

日期：2026-12-14　分支：main　NEW bin md5 `6da87aaea0778c919cf784bebbaf7af2`
（k372b bin `6e85d2d7` → 本刀码面唯一改动 `part15-positional.js` +58/−1；commit `9d6a7e56c`）

## 目标

k373b 勘形收口挂账（撞刀收敛归本席）：streamBefore/prepend 位物化 SCRIPT
无身份 → 外链永不执行；子测 A「close() rejects with HierarchyRequestError
if referenceChild is removed after a pending parser-blocking script」close
误 fulfilled、defer 照跑、after-removal 照落。

## 勘形（probe 链三轮定谳，探针页 sweep 前已删）

- **p4a 二分**（before+slow 极简形）：身份补章前 kick h=undefined＋s96-in
  未达＋write 15ms 同步跑完全 chunk；identity-first 补章（章贴 flushStashS
  落位 wire 之前＝handle 随 insertBefore 入树）后全链绿：blocked 窗真实
  （write@17ms／slow@~820ms＝500ms hold）、exec369 live=true、ev=["slow"]。
  kick 块内补章形被证伪：mock 章与宿主树节点断链，exec369 qSA 复验兜底同
  handle 永远 miss（live=false SKIP）——章必须先于 wire。
- **probe3 仪表**（子测 A 忠实复刻＋40ms 轮拍＋shim trace dump）：
  - 第二层显影：身份修复后 close 仍 fulfilled、ar=1、defer 照跑——位移
    发生在 resume drain **中途**（inline 执行内），refpn=ph 稳态（stale 槽：
    `_zwSelPendingParent` parentHandle 形，s325 清槽门只清 parentSel 形）。
  - 标记表拍：`tbl377 sels=1 hds=0 refsel=#ref selHit=1`——页面侧标记键
    命中，但 shim 侧锚 facade `sel=none h=none`（流物化 mock 两章全缺；
    remove() 章落在页面新铸 facade 的 sel 上，锚对象查不到）。
  - 判据证伪两连：`containerS.contains(refS)` 沿 `_zwNodeContains` 的
    other.parentNode 上行走 stale 槽链恒真；标记表直查对无章锚不可达。
  - **决定性拍**：容器 `childNodes` 视图成员身份扫描——活 `inV=1`、页面
    remove() 后**同刻** `inV=0`（nk 4→5 稳定）、不依赖任何身份章。
- 判读域注意：方法体内 `this` 是 mask proxy 解包后的引擎形 wrapper，
  `__zwSelector` 只在页面形 get trap 供应（k372b 注同族）——身份键查对
  此形天然失效，视图成员是唯一不依赖章形态的同步真源。

## 刀面（part15 两 hunk）

1. **flushStashS SCRIPT identity-first 补章**（`__zwFragNoExec` 盖章后）：
   `__zw_create_element('script')` 章＋`_zwHandleCreateTag` 登记，容器门
   （fragment-face inert 域不盖章，R368 同口径）＋无章门（append/嵌套位
   既有 R368 章先至，本臂 no-op）。落位后自动执行由上方印压制（s120 门
   `_s97ibFrag` 先置拦截，双执行根除序同 k356）；k369 kick 摘章＋run-once
   清理照常。spec：prepare-the-script-element 取回臂以元素身份为前提。
2. **`_p15AnchorDead` 'before' 判据**：保留 pn 检（模板容忍形不变）＋
   **创建时基线门**——`anchorInVBaseK` 在锚快照同步域扫一次
   `containerS.childNodes` 身份成员；基线在视图→成员离席＝位移/moved-out
   真信号；基线不在视图（wired facade 重包裹/模板 contents 路由视图语义
   待证）→回落 pn 检原行为零变化。严格 additive：活锚基线在视图→扫描
   零误伤（写拒族 12 案与 pending-text 案不翻）。

## 判读

**solo**：bs 8F→6F（GONE 恰＝子测 A＋F6 prepend close-waits，零 NEW）；
insertion-logic 149P/4F（残面＝k354 挂账 adopting-target ×3＋table foster
×1 恒）；pending-text 26P/0F rc=0 恒；probe3 判定行 close-rejected:
HierarchyRequestError＋ev=["slow","control"]＋ar=0＋bb=1。

**dp 全腿电池**（bin 6da87aae、head 9d6a7e56c、树含兄弟 k378 在飞 WIP
part04/06＝混合域按页族归因）：3229P/256F/2T raw；剔 zz-*（兄弟 k373b/
k373c 探针页 18F＋锚侧 1F 设计行）后 **3229P/238F vs k372b 锚 3224P/243F
＝ +5P/−5F、P2F=0、T 双侧恒等（TT report-only/reporting 两页）**。GONE-F
五案全落 k377 族零 qS 族混入：子测 A、F6 prepend close-waits、
prepend link-stylesheet 不阻塞外链、TT override streamAfter/streamBefore
双案（①身份补章使流内 script 真实取回执行→TT override 判据体事件到达）。

**dom 保险腿**（60586P/130F vs r2 锚 60690P/130F）：462 页页级对齐漂移
仅 2 页＝Range-mutations dataChange −28／replaceData −76＝已知 ±150 截断
抖动族（dom-leg 基线在案）；F 集 130 名恒等、T 零漂移、P2F=0。

## 挂账

- 子测 B 跨 realm：factory placeholder 收养进父文档——`_p15Connected`
  跨 realm 失败（handle 章在父 realm、iframe realm qSA 查不到）＋inline
  在 iframe realm 求值（`window.ref_removed` 是父窗口的）。
- 祖先章 stale 槽链读误活：remove 的是祖先非锚自身时，视图成员扫不到
  （锚仍在容器视图？否——祖先移除连坐 splice 会同步；真缺口＝锚被移入
  已移除子树再回挂的中间态）。引擎侧统一修（parentNode 槽链 stale 家族）。
- replaceWith/prepend 锚 stale 暴露：同形槽链理论上可达，无实案驱动未扩
  （insertion-logic 相关案全绿）。
- blocking-script 余 6F：mutations-insertion-order／inline-write-own-stream
  ／unclosed-script-already-started／stylesheets-not-block／document.write
  ／realm-displacement-crash（B 案）。
- trickle hold 睡 JS 线程 off-thread 化（k370 挂账续）。
