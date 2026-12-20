# 刀192 洞写者家族收口——k191 FIXME「写入者未定谳」定谳＋全家族 [[Set]] 分流防护

日期：2026-12-05 · 席位：wptfyi-dom 主线 · 终 bin：`168725a06e41820767a177f031b8e5ea`
（release zero-wpt-runner；批一 `e004528e2c465328ba3310cca22d8fde` 暴露 ws IIFE 越界后重建）

## 1. 写入者定谳（k190/k191 FIXME 闭合）

k190 FIXME（「空洞写者未定谳」）与 k191 FIXME（「静态全量扫描未定位写入者」）的写入者
本轮定谳：**动态 append 可见性桥上的 pending/桶簿记数组写**。污染（共享 `Object.prototype`
index key setter，WPT window-named-properties t10/t11 形）使一切经 `[[Set]]` 的数组写在
被污染下标被分流（`Array.prototype.push` 的 spec 步骤即 `Set(O,k,E,true)`——探针实证）。
宿主 apply 滞后窗口内 gETB/body.childNodes/qSA 全靠 JS 侧 pending 桥——登记 push 在
index '1' 落洞即：条目缺席＝一步滞后（gETB 3→3→4→5），洞位 undefined＝集合幻影槽＋
ownKeys `"undefined is not a valid property name"` crash（k190 整页 crash 同签名）。

写入者站点族（本轮钉实的完整清单）：

| 站点 | 位置 | 症状 |
|---|---|---|
| `_zwPendingAdded.push` | part05:18701 | 文档级枚举丢动态子＝gETB/qSA 一步滞后 |
| `_zwPendingRemoved.push` | part05:18683 | removed 表洞＝pendingRemoved 漏斗失效 |
| 桶 `_pb.added.push` / `_pb.removed.push` ×2 | part05:18534/18508/18511 | childNodes overlay 丢子/残影 |
| R371 桶迁移 `_r371dst.added.push` | part04:13500 | 跨桶迁移丢条目 |
| R51 fallback `_r51FbB.removed.push` | part04:10149 | fallback 桶洞 |
| `_zwPendingDeepFind` outD/stkD push | part06:190/194 | 深扫丢命中/吞子树＋洞位 undefined 直进查询集合（qSA 尾随幻影） |
| R140 live childNodes 同步环索引写 | part04:3532 | `document.body.childNodes` 缺槽（bodyLiveNL 钉面） |
| overlay 合并 `res.push`/中位 splice/摘除 splice ×2 | part05:17096/16866/16903 | 视图装配丢条目/位移丢条目 |
| 13 处 childNodes append 臂（shadow/factory/ccf/K123/mock doc/template content） | part03:2269/12963、part05:4762/4924/5024/5031/5417/5422/5494、part06:12897/15451/15541 | 对应镜像缺槽 |
| runner timers stub splice 插入 | tests/wpt-runner/src/testharness.rs | k190 整页 crash 根因（FIXME 闭合） |
| 既有批（压缩前已落）：集合构造/gate/HC/NA/qSA/SELECT/form/_zwLiveCollections 注册表/_r198Target 拷贝环 | part03/05/06 | k190 四症状主体 |

修法三原语（part05 `_zwSafePush`/`_zwSafeRemoveAt`/`_zwSafeInsertAt`）：`Object.defineProperty`
索引写走 `[[DefineOwnProperty]]` 免分流；append/定点摘除/中位插入与原 push/splice 观测语义
恒等（无污染路径逐位等价）；O(N) 量级与 splice 位移同阶，bulk 尾插快路径保留。

## 2. 控制组定谳（HEAD bin 对照）

控制 worktree `zw3-k192ctl` @ `1bcd03da1`（HEAD shim，无刀192 字节），
bin `e6e05e3041a89bc37721cd2b7c06ea81`，zz-k192-dyn 探针（iframe realm 污染＋动态 append）：

- step1 gETB=3/step2 gETB=4：**一步滞后在**（k192 修复后 4/5 即时）
- q2[1]=undefined：**index '1' 洞在**
- `Object.keys` THROW "undefined is not a valid property name"：**k190 整页 crash 签名在**
- bk 两翼 undefined（iframe 建＋删后 body.childNodes 幻影槽）：**HEAD 同形＝既有面**，
  污染无关（clean 页同形）→ 非 k192 回归，挂 k193 候选
- wnp 语料 solo 7F：控制与修复 bin 同计数（真面残池不因本刀翻面）

## 3. 验证矩阵（bin e004528e）

- 钉测 part239（debug lib，test-guard 4G/8G/900s）：6 cap 全绿——pollutionLive（页面侧
  分流边界保持）/getByTagColl/docScriptsColl/qsaNodeList/pushUnderPollution/bodyLiveNL
- 探针页：anat（qSA len3 密集 ownKeys 全）/arms（t4 getter/t8 writable:false/t10/t11 四形态
  gETB+dS 完整）/dyn+dyn2（污染臂 gETB 3→4→5→6 即时、qSA=6 全 SCRIPT 密集；clean 臂同形）
- 语料 solo：window-named-properties-object **6P/7F 与锚逐行恒等**（零翻面）
- k191 钉（part238_npo_pins）：绿
- fmt RC=0；探针页 9 个批前全删（副本归档 evidence/k192-solos/）

## 4. 批程判读（flock /tmp/k192-legs.lock，bin 四照会）

**批一（bin `e004528e`，BEFORE/MID1/MID2/MID3/AFTER 恒等）**：

- webidl 443P/11F，454 行多重集与锚**逐键恒等零迁移**
- dom 60,277P/3F/4T：F 集双侧恒等（3F）；T 5→4 差＝interface-objects 整页 Timeout
  合成行（k191 触发/本轮未触发，既有 ~13% wobble 基线，23 子测行双侧全在）；P 差
  ＝Range-mutations dataChange −7/replaceData +10 截断抖动（已知噪声族）
- runner units 330P/0F/76I 锚恒等
- **englib 4605P/10F——5 新红全部 `t8k_websocket_*`，根因＝跨 IIFE 单元可见性**：
  `WebSocket.prototype.addEventListener` 的 `_zwSafePush` 调用（压缩前批引入）落在本文件
  28391 行 `})();` 之后的 **WebSocket 独立 IIFE**（28391..30099）内，而 `_zwSafePush`
  是 part01..06 主 IIFE 闭包内名——跨单元只有 `globalThis.__zw_*` 出口约定，
  运行时 ReferenceError（deepFind/qSA/ccf 等 IIFE-1 域内站点全绿所以 pin/语料未曝光；
  全仓清查 `_zwSafePush|_zwSafeRemoveAt|_zwSafeInsertAt` 在 part01c..part18 及
  part06>28391 域仅此一处越界）。修复＝ws addEventListener 内联 defineProperty
  append（注释记单元边界），ws 五测定向复跑全绿（6 passed/4609 filtered）。

**批二（复跑，englib 全量＋release bin 重建＋webidl/dom/units 三腿新字节重绑）**：

- 终 bin **`168725a06e41820767a177f031b8e5ea`**（BEFORE/MID1/MID2/AFTER 四照会恒等；
  二进制特征串 `WebSocket 单元 IIFE` grep=1），源码冻结 part06+testharness+part239
  `3a336c3f0bbcc37b8830e884736adf98`
- englib **4610P/5F＝锚恒等**（5 红逐名恰为预存名单 r138/t54/r41/r2979/wc_m1，ws 五红
  清零零新红；part239 `test_polluted_proto_collection_integrity_k192_pins` ok）
- webidl 443P/11F，454 行多重集**与锚逐键恒等零迁移**
- dom 60,216P/3F/4T：**F 集双侧恒等**（3F）；T 差＝interface-objects wobble 合成行
  （本轮未触发，23 子测行在案）；P 差＝Range-mutations replaceData −70/dataChange
  +12 截断抖动（已知噪声族 ±150 带内，F 集零差排除真迁移）
- runner units 330P/0F/76I 锚恒等；fmt RC=0

**批级结论**：语料零 outcome 迁移（webidl 逐键恒等×2 批、dom F 集恒等×2 批）＝k192
清洁路径观测等价成立；englib 唯一暴露面（ws IIFE-2 越界）当场修复并以终 bin 全量重验。

## 5. 残余面挂账（不动刀面，逐条归因）

1. **splice 中位插入热路径**（insertBefore/insertAdjacent 树 mutation 臂）——声明 out-of-scope：
   R3254-E2 教训（O(log N) 二分变 O(N) 热路径回退）；污染语境下中位插入分流＝潜在残池
2. **桶内 splice 簿记**（`_zwOcSpliceMaint` 水位路径）——内部记账，视图面经 merge 环已护
3. 解析/序列化 scratch push（`_zwMBuildBodyTree` 2908/2953/2986/3011、XML 3574/3581、
   parser root 8482/8558、mock insertAdjacent part03:13380/13413）——构造期一次性，无 pin 覆盖
4. 内部注册表（history/perf/MQL/BC/mutation-record 队列）——消费方已有守卫
5. **页面侧数组**（realm 隔离域，k183 挂账）：页面自己的数组分流仍发生（pollutionLive 边界钉保持）
6. **iframe 生命周期 body.childNodes 幻影两翼**（污染无关、HEAD 同形）——k193 候选
