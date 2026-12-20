# k373d 桶死条目构建期并入门判读收账（2026-12-14）

## 定谳

bs 页 #1「DOM mutations inside streamed parser-blocking script maintain correct
insertion order」根因＝**pending 桶跨子测滞留的死条目经 R333 构建期并入进入
children 视图**，非宿主树双插。宿主树真单份（v6/v7/v8 三重证据闭环在案）。

v11 五子测全序列复现（bin c91a56ac 前身 fdd3a01a）：第 6 项身份完整暴露——

```
script#[h=__n12][src=resources/slow.sub.js?pipe=trickle(d0.1)&t=2][D]
```

残留幽灵＝s1 multi-blocking 子测的 slow-2 外链 script（handle __n12，死条目
isConnected=false）。机制：s1 流物化 4 元素入桶 added → s2 开头 replaceChildren
摘出宿主＋清 `_zwNodeParent` 反链，removed 记账的宿主 wrapper 与桶 added 条目
identity 异 → 对冲 miss，桶条目滞留 → s4 首读 children（本页首次 children 读，
bs 页前 4 子测全读 events 不读 children）走 `_zwMakeCollection` 构建期 R333 并入，
死条目并入集合＝尾部多一空 id。

## 判读 bin 链

| bin | 字节域 | bs 结果 |
|-----|--------|---------|
| e9405c23 | k377 提交版＋刀①（R333 真含门） | 24P/6F（外链幽灵 7→6 剔一个，inline 残留） |
| 7114c21c | ＋刀②维护器清扫＋push 门 | 24P/6F（s4 不走维护器＝新建 collection） |
| 0ea647d9 | ＋刀③章缺失降级臂 | 24P/6F |
| fdd3a01a | ＋刀④双向死条目判据（仅维护器） | 24P/6F（r4，六刀全空过的原因＝判据没挂构建期） |
| c91a56ac | 刀①扩展双向判据（构建期同款）＋兄弟 k379 part15 abort 冲刷 | **26P/4F＝#1 翻绿＋#3 翻绿** |

归因分账：#1 归 k373d 死条目臂（v11a bin fdd3a01a＝纯 k373d 四刀域 10:29 构建、
k379 part15 落盘 10:33:59 前的字节——v11 六项含 __n12；v11b bin c91a56ac 五项
干净，唯一 part05 diff＝死条目臂，__n12 剔除机制在 R333 构建期门域）；#3 归
k379（fdd3a01a 纯域 #3 红，其 part15 abort 持留冲刷注释明修该域；k373d 死条目
臂不触 abort 执行域）。

四刀空过的原因（v10→v11 探针定位）：刀②④双向判据挂在维护器循环——只对
**已存在的** collection 跑；bs #1 是本页首次读 children（新建 collection），
构建期并入走 R333 原门。刀①当时只有「host 真含→剔」单向臂，缺「host 不含＋
反链无→剔」死条目臂。「前子测读 children 建缓存」假设错误（v10 双子测探针
复现出的是缓存路径 artifact，非 bs 形态）。

## 修复（part05.js 刀①扩展）

R333 构建期并入门改双向判据（与刀②④同式）：
`(_k373dInHost && (_k373dCross || _k373dAge == null)) || (!_k373dInHost && !_k373dLink)` → skip。
真 pending（反链在＋host 未含，k377 章孤儿域）双不命中＝可见性保真。

## 验证

- bs solo（c91a56ac）：**26P/4F**＝#1 mutations order ＋ #3 abort unclosed 双绿
  （#3 归兄弟 k379，见归因分账），残 4F＝#2 inline self-write／#4 stylesheet／
  #5 document.write（k372b 锚既存红恒）＋#8 displacing ref_node（timed out，
  跨判读域 wobble：k373c bs7 判读 Pass 在案、k378 判读起恒红、r4 四刀前已红
  ＝非本刀引入，锚位移域挂账）。
- v11 探针五子测（c91a56ac）：s0-s3 Pass 恒，s4 ids=`["p1","","from-script",
  "p2",""]` 与期望逐位一致（d1/d2 死条目剔净、5 真成员保真）。
- stream-insertion-logic solo：**149P/4F 恒**（k377 基线逐位一致，残 4F＝k354
  挂账 adopting-target ×3＋table foster ×1）＝零回归。
- dom 语料全量腿（686 页，bin c91a56ac 混合域＝part05 k373d 五刀＋part15 k379
  abort 冲刷，k379 域与 dom F/T 面不相交）：**60419P/130F/6T** vs k378 锚
  60464P/130F/6T（k372b 基线 60690P/130F/6T＝累计 −271）——F 集页级聚合 51 页
  130 子测级 Fail **comm 逐页恒等**
  （k373d-dom-fset-comm-empty.txt 零行；对 k372b 工件 cmp 逐字节 IDENTICAL）、
  T 集 6 页恒等、P −45（vs k378）／−271（vs k372b）全落
  Range-mutations 双页已知 ±150 抖动带＝零回归。

## 记账

- 探针页 zz-k373d-mut.html gitignored 不入库；判读剔 zz-* 纪律承。
- v10 双子测缓存形态新发现（s2 close 后只剩 p2+inline script、p1/外链 script
  消失）＝缓存复用路径的独立缺陷嫌疑，非 bs 页形态（bs 页不读缓存），挂账另勘。
- #8 displacing ref_node＝跨判读域 wobble 挂账（k373c bs7 Pass 实证非恒红）。

## dp 电池对账（bin c91a56ac，2026-12-14 11:03 完跑收口）

单跑定谳：91 ZWRT-PAGE 全 distinct（88 正式＋zz-k373b/c/d 三页留置双侧剔除）
无 2× 碰撞形；10:56:59 setsid detached 中性名发射→11:03:40 完跑；孪生席 k379
电池账（2026-12-14-bat379-k379-unclosed-script-abort-materialize.md 判读节）
同记本次发射＝双席共认 bin 单跑。bin 副本 md5 c91a56ac 恒等（净树重建）。

- 净剔 zz：**3231P/236F/2T** vs k372b 锚 3224P/243F/2T＝**+7P/−7F**
- 门：NEW-F=0（P2F）、Timeout 多重集逐字恒等（2=2）、正式页集 88=88 comm 空
- GONE-F 7 案（k373d-bat-gone-f.txt）＝k378 已计 5 案（tt override ×2＋
  stylesheet prepend＋bs prepend close-waits＋bs before close-reject）＋
  本轮 2 案：bs #1 mutations insertion order 归 k373d（本刀死条目臂）、
  bs #3 abort unclosed already-started 归 k379（part15 abort 冲刷）
- 对 k378 基线 3229P/238F/2T 算术闭合 +2P/−2F＝**计分 domparsing +2**
  （k373d entry 计分口径「bs #1 翻绿待下次 dp 电池对账吸收」兑现）
- bs 页电池 F=4 与 solo 判读 26P/4F 一致；证据：k373d-bat-dp-full.log.gz
  （531KB 原始 log）＋k373d-bat-gone-f.txt。
