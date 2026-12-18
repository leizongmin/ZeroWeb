# k439b 前刀补充：not-fully-active 6F 当前 bin 持续性＋差分信号（只读，seat 3d38c415，2026-12-19）

- 权威基线＝k439 recon（evidence/k439-candidates/not-fully-active-gate-recon.md）§1 五子面表＋§8 Face D 草案＋§9 顺延账——本档不重复其分析，只记 k439 落库后到当前 bin（k442c 电池，A 154112ec／B 3c3a63e5 双臂）的增量事实。

## 1 · 持续性对账（当前 6F == k439b 顺延账）

k442c 电池双臂逐页恒等 6F，与 §9 顺延账逐项闭合：

| 顺延账项 | F | 当前形态（k442c b 腿 log） |
|---------|--:|---------------------------|
| Face D 路径站（capture 虚位） | 1 | capture 案 got ["target"]——帧 doc capture listener 仍完全不可达 |
| handler IDL 案（node document 门未落） | 1 | expected 0 got 1 |
| compiled handler（c 面孤立） | 1 | expected "function" got "object" |
| AbortSignal abort 门（part02 k438 席域） | 1 | expected 0 got 2 |
| navigated（刀面已落待无 TO 轮验） | 1 | expected 4 **got 7**（见 §2 差分） |
| realm ctor（d 面 k195 挂账族） | 1 | adopted #1 sanity instanceof false got true——**归档不修** |

可行动刀面＝5F；d 面维持 k439 裁定不动。

## 2 · navigated 面 8→7 差分（新信号）

- k437 冻结 log（k439 recon §2）：「count 4→8 翻倍形」＝4 listener 面导航后全部复跑。
- 当前 k442c log：expected 4 **got 7**——恰 3 面复跑，**1 面已被 k439 门收**。
- 归属推断：被收的面大概率是帧 win EventTarget 自派发（k175 自门「win 失活即全跳」消费 `__zwSuperseded` 章）；仍跑的 3 面（帧 doc 本地 store `_zwDispatchLocalDoc`／元素树 proxy fire／handler IDL 槽）说明**导航换 document 的 supersede 章未达**或 `__zwFrameInactive` 谓词在导航路径为假——k439 §6 探针绿的是 remove 面（removeChild destroyed 分支），导航面（entry 管线 part01:6759 `previousWin` 盖章点）未被语料路径触达或语料 navigateFrame 不走 entry 管线。
- k439b 探针#1：导航后在帧域 instrument 读 `win.__zwSuperseded`／对旧 doc 做 `__zwFrameInactiveTarget(oldDoc)` 直调，一刀分辨「章未盖」vs「谓词假」。

## 3 · compiled handler 面假设（c 面）

- 症状：帧元素 `setAttribute("onclick",…)` 后 `typeof element.onclick` 得 `"object"`（主文档 face 既有 Pass）。
- 假设：k266 handler 槽 record（`_zwK266SlotSet`／`_zwK266HandlerWrap` wrapper 族）在帧域元素的 getter 返回 record 本体或 wrapper 外层对象——探针：帧域设 handler 后读 `element.onclick` 的 typeof 与 constructor，对照主域。k439 §6 表「handler callback 门」案已证 wrapper 印记透传臂在 k439 刀面成绿——本面是**同一槽族的 getter 读出脸**，与 k439 写入面互补。
- 定位面：part02/part04 k266 槽族＋帧元素 handler getter 分流（实现期 grep `_zwK266SlotSet` 消费点）。

## 4 · 其余两面无增量

- Face D：§8 草案（三世界 store 拓扑＋capture/bubble 站序＋bubbles 门＋四 stop 旗合一）仍为完整实现计划，当前 1F 形态与 §8 勘察无出入。
- AbortSignal：1F 形态不变；gate 落点＝part02 abort 派发头插 `__zwFrameInactiveTarget(signal)` 同构门（实现期定谳 part02 abort 派发站点）。

## 5 · k439b 成刀建议序（供认领席参考）

探针#1（导航章）→ 探针#2（k266 getter 脸）→ Face D 路径站（§8 草案直行）→ abort 门 → handler IDL node-document 门 → 拼接体语法门 → solo ×3 乘数（四页＋callback 页＋adopted 页）→ 双臂电池（NEW-F=0 硬门；GONE-F 期望恰 5；navigated 若章点修复则 6）。

注意与 k443 在飞刀面（part04.js/part06.js/query.rs）的碰撞：k439b 触面 part02/part03/part05＋part01（若章点需补）——part04 无交；**part03/part05 与 k443 无交**（k443 三文件不含），发射窗遵守双席静默。
