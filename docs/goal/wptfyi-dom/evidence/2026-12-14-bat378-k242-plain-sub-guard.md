# bat378 / 刀k378：querySelector settle 窗单匹配 miss 定谳——K242 重排门 plain 子污染

日期：2026-12-14　分支：main　NEW bin md5 `826ae2f064193cb652afc27c7c102e93`
（k372b bin `6e85d2d7` → 本刀码面唯一改动 `part06.js` K242 重排门防御 +5/−1）

## 目标

k372b 挂账#2「querySelector settle 窗单匹配 miss」：arb10 决定性拍
`qHandle:"null"` while `qsaSet:"__n6"`（同 selector 同刻 qSA 命中、单查返
null），selector `#placeholder > script:nth-child(1)`。claim 前嫌疑＝s81 id
约束门（part05 `_zwSelIdConstraint`）对 plain 子 wrap 产物 id 读失败。

## 勘形（zz-k378-probe 五轮迭代，探针页 sweep 前留语料）

流物化场景复现（`streamHTMLUnsafe({runScripts:true}).getWriter()` 写
slow.sub.js?pipe=trickle(d0.3) 阻塞脚本 + inline marker script；三拍采集
settle/inline/late）：

- **二分拍（probe4）**：`script`（纯 tag）命中、`#placeholder` 命中，
  `script:nth-child(1)`/`#placeholder script`/`#placeholder > script`/全串
  全 miss——**唯一点位流物化 script 的形态全 miss，非简单形（组合器/伪类）
  全 miss，与 id 无关**（s81 嫌疑排除第一刀）。
- **SIH 直调拍（probe5）**：`__zwSihLocalView=true`（页首 replaceChildren
  置位），INLINE 拍直调 `__zw_query_match` 与 `__zw_query_match_sih` **双
  命中**——miss 不在分派门变体，在 hit 之后的剔除门。
- **门链埋点拍（probe6，part06 四处临时 trace，判读后撤）**：
  `post-K242 hit='null'`（**JS null**，String(null)）——主路径 hit 原是
  命中串（直调双命中实证），进 K242 门后变 null；s81c='null'（s81 门
  未参与，`script:nth-child(1)` 最终段无 id → 约束 null，实现正确）；
  未到 pre-s44（hit falsy 短路）。**K242 重排门定谳**。
- late 拍 trace：hit 保持命中串、`_zwK242MovesActive()`=false 门不进 →
  命中——时序吻合（流物化 moves journal drain 后门静默）。

## 根因机制闭环

1. INLINE 窗 `_zwK242MovesActive()`=true（流物化 mutation moves 在册）。
2. K242 门全查 `__zw_query_all(sel)` → `_zwK242ResortProxies(
   split.map(_zwQueryWrapIdentity))` 重排取 live 序首。
3. 序首＝流物化 script 的 handle proxy——k372b 定谳的**盖章 plain 子**，
   handle proxy `__zwSelector` 恒 **null**（part03 s111 同族；s44 句柄形
   移除条目同值）。
4. 旧形 `__zwSelector !== hit`（null ≠ 命中串）→ **hit = null**。
5. 后续门 hit falsy 全跳 → R51c 回落不接组合器形（仅 `#id`/纯 tag/属性
   compound/s81 pull-in）→ **return null**。
6. qSA 路径无此污染（列表项 split 字符串直用，包装在返回点、不回读
   `__zwSelector`）→ 同刻 qSA 命中——arb10 不对称形态逐位复现。

旁证：s44 复查臂同款重排已有防御（`.__zwSelector` truthy 才收）——主门
漏配同款防御。

## settle 拍伴影核销（非缺陷，不修）

settle 拍（write1 resolve 后、阻塞脚本窗）qs null：非 sih 直调
`__zw_query_match` 同空 + trace 显示 K242 前 hit 已空 + qSA 空列表 +
htmlLen:75——**host 视图本来没有该 script**（物化未完合理态），非 SIH
stale 过滤误剔。刀121b 注记「过滤价值前提＝新代可回退」的流物化变体在
现窗无害（视图真空非误剔），不扩刀面。

## 刀体（1 文件，+8/−1 净）

- `crates/engine/src/js_dom_shim/part06.js` K242 重排门（querySelector
  主命中点）：序首取值独立 `_k242first`，**仅 `typeof === 'string'` 且
  非空才替换 hit**——plain 子首（`__zwSelector` null）无法以 sel 形表达
  序首校正 → 保守保 host 命中（sel-proxy 首照常替换，zz-k242-probe1
  校正语义不变；s44 复查臂既有同款防御对齐）。风险面：plain 子排首窗
  返回 host 首命中（树序可能非 live 首）——序偏差误差异从「漏命中」
  降级，且 K242 probe 语料（sel-proxy 面）零接触。

## 判读

### solo（bin `f6c78cd1` 双防终形 + 合成态 `88475bfb` 复绑）

- bs solo（stream-html-parser-blocking-script）：**22P/8F/0T 保持**——与
  k371/k372b 锚逐字恒等（双 bin 各跑一次，part04 防御加入前后一致——bs 页
  miss 场景在 document 域，part04 element 域防御零行为变化符合预期）。
- pt solo（stream-html-pending-text）：**26P/0F 保持**。
- K242 原钉面配对页 solo（合成态 `88475bfb`）：Element-matches.html
  **669P/0F**（与 k242 刀记录 669P 逐字恒等——s81 比较器/sel-proxy 校正域
  零漂移）＋DocumentFragment-querySelectorAll-after-modification **1P/0F**
  rc=0。

### dp 电池（合成态 bin `88475bfb` 首发 → 纯净 bin `6da87aae` 归因反转）

- 首发电池（88475bfb＝当时 HEAD ad9e8e4eb + 本刀双防 + k377 席**当时未
  提交**工作树字节）：89 页（含兄弟席 zz 探针 1 页）→ 全局
  3228P/255F/2T；剔 zz-*（双侧）**88=88 页集恒等、3228P/239F/2T vs 锚
  （k372b bin 6e85d2d7）3224P/243F/2T——子测级多重集 comm 双向各 4 行，
  Fail→Pass 精确对转、P2F=0、orphan=0**。
- 翻绿 4 子测：tt-pass-trusted streamBefore/After override ×2、
  stylesheet-does-not-block prepend external script、bs close-waits
  prepend。初判误归 k377 在飞面——**k377 提交（9d6a7e56c）后现场反转**。
- **归因反转三证（定谳＝翻绿全部归本刀 K242 双防）**：
  ①k373c 席电池（bin 38ae6bed＝k377 提交版字节裸态，master k373c entry
  在案）对 k372b 锚**零 diff**——HEAD 裸态无翻绿；
  ②k377 提交后本 clone 工作树剩余 diff **仅本刀两文件**（part04 +6/−1、
  part06 +9/−1）——纯净 bin `6da87aae`（HEAD 9d6a7e56c + 仅本刀双防，
  与 k373c entry 记载同一字节域）；
  ③纯净 bin solo 三页翻绿**全部复现**：tt **18P/0F**（锚 16P/2F，×2
  翻绿）、stylesheet **6P/3F**（锚 5P/4F，external 翻绿）、bs
  **24P/6F**（锚 22P/8F，solo 语境 +2P/−2F）；pt **26P/0F** 保持。
- 红因机制重解读：tt ×2 判据体首断言 `document.querySelector("#container")`
  ——流物化窗 K242 plain 子污染 miss → container null → 子测 throw（
  「did_run=k377 kick 面」初解读被 k373c 零 diff 反证勘误）；stylesheet
  external 同型查询 miss → throw → close 挂 → `timed out`；bs close-waits
  `expected null got second-chunk` 的「多给」红形与防御方向张力保留开放
  叙述（落位时序×查询面交互；实证归因强于红因中介推理）。
- 纯净 bin dp 电池复跑（bin `6da87aae`，判读域绑提交字节，
  /tmp/k378-dp-full2.log）：**88=88 页集恒等（GONE=0/NEW=0）、
  3229P/238F/2T vs 锚 3224P/243F/2T ＝ +5P/−5F 子测级精确对转、
  P2F 空、orphan=0**。翻绿 5 子测＝首跑 4 ＋ bs streamBeforeHTMLUnsafe
  close-reject（第 5 子测首跑合成态未翻＝k377 旧工作树字节与提交版
  差异窗内，纯净 bin 翻；bs solo3 24P 与电池本页 24P 同数复现）。
  **计分 domparsing +5P（锚 3224→3229）**。
- 墙钟纪要勘误：复跑窗口全空 55s 完跑 88 页为真（首跑 20min＝k377 席
  并发 build/探针腿 CPU 争抢拉长——「墙钟争抢伪象」族追加实证；
  bs 页 solo ~20s 与 55s 全电池自洽）。
- 发射纪要：首发 CC 后台 Bash（600s 默认超时杀链风险）→ TaskStop 后
  setsid detached + test-guard + 中性名副本重发；首发射竞态（guard 先于
  cp 启动 exec miss）经 cp 先行序修正；k373b 席 180s 探针腿在飞窗让位
  后发射；k377 席 dom 腿（/tmp/k377bat/，5400s）占窗时 dp 复跑再让位
  （时敏 trickle 页防墙钟争抢毒化翻绿判读）。

### dom 保险腿（bin `272e9461` ＝ 本刀双防 + k377 提交窗前工作树字节合成态）

- **60464P/130F/6T**（442 页，orphan=0）——对 bat372b 基线
  （60690P/130F/6T，/tmp/k372b-dom-*）：
- **F 集 130 页级聚合计数形 cmp IDENTICAL**；**T 集 6 cmp IDENTICAL**
  （工件形状勘误：k372b 工件为页级聚合计数形 `page<TAB>count`，本席子测
  行形须同形化后再 cmp——行形状不对称直接 cmp 必假 DIFF）。
- P −226 全落 **Range-mutations 双页**（dataChange 1038→918 −120、
  replaceData 1050→944 −106）＝在案截断抖动族 ±150 摆幅带内
  （k363/k365/k369/k371/k372b 反复记账），442 页中其余 440 页零漂移，
  零新 F 零新 T——**本刀（含合成态 k377 面）对 dom 语料 F/T 面零扰动
  直证**。字节域勘误：272e9461 与纯净 6da87aae 差异＝k377 09:07→09:38
  提交窗演进（k373c probe4/probe14 同域行为等价先例证＋本腿 F/T 全集
  cmp IDENTICAL 传递），不重跑、如实记档。

## 验证序列全收口

探针三拍定谳→修绿（probe4 二分/probe5 SIH 直调/probe6 门链埋点/
probe7-8 修绿复跑）→ shim 拼接体 37 part node --check PASS（三轮）→
bs solo 22P/8F/0T（合成态双 bin）→ pt solo 26P/0F（三 bin 恒等）→
K242 配对页 669P/0F＋1P/0F → dp 电池 88=88 页集恒等 P2F=0 → 纯净 bin
归因反转三证（k373c HEAD 裸零 diff＋工作树仅余本刀面＋solo 三页复现
18P/0F、6P/3F、24P/6F）→ dom 保险腿 F/T cmp IDENTICAL →
zz-k378 探针页 sweep 零残留 → fmt（.rs 零改动免）→ guard/commit/push
（收尾链）。

## 挂账

- 本刀 K242 防御的序偏差残余面：plain 子排首窗返回 host 首命中（树序
  可能非 live 首）——spec 序违反从「漏命中」降级保留；正式语料无受害
  页（dp/dom 双腿零扰动），深项（plain 子 sel 形表达）挂账。
- settle 窗（物化未完窗）查询 miss＝物化时序面伴影，非本刀域
  （host 视图真空非误剔），k377 流物化域收口后自然重估。
- k377 席在飞面（part03 埋点/part15 位移真源＋补章）未推——本刀 dp
  +4P 归因拆账待其收口对账。
- k371/k372b 既有挂账不变。
