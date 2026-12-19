# html-new-feature-semantics — master.md

**状态**: Active（2026-12-19 立项，尚未点火）
**前驱**: `docs/goal/archive/html-semantics-compat.md`（2026-12-19 归档，缺口面移交）

## 缺口清单（2026-12-19 立项基线，承前驱 s1026 DC-2 盘点⑤）

| 族 | 域 | keys 数（前驱盘点口径） | 现状锚点 | 状态 |
|---|---|---|---|---|
| customizable select 谱系 | forms | ~150 | shim `part04.js`＋`crates/dom/src/query.rs:334/1598/3360` | 部分实现恒值挂账 |
| dialog closedby 族 | interactive-elements | ~34 | `crates/engine/src/dom_bridge_tests.rs:1617`（corner-cases 29F 毒化链） | closedBy 面已有，corner cases 挂账 |
| img current-pixel-density | embedded-content | ~13 | `crates/engine/src/pipeline/extract.rs`＋shim `part04.js`（tests part88/pipeline.rs） | 部分实现恒值挂账 |

keys 数为前驱 s1026 现读盘点值；M1 需按字节读口径（s982 判例承）逐族精查并
与前驱盘点对账后更新本表。

## 里程碑状态表

| 里程碑 | 状态 | 说明 |
|---|---|---|
| M1 基线与缺口精查 | 未开始 | 逐族 keys 清点＋shim 现状对照表 |
| M2 customizable select 族 | 未开始 | 最大杠杆优先 |
| M3 closedby＋img density 族 | 未开始 | 收尾 |
| M4 总收口归档 | 未开始 | README §4 DONE 判定 |

## 碰撞管理记录（run-rules §9/§10）

- 2026-12-19 立项：与 rendering-compat（渲染面不越界）、wptfyi-html 通道流
  （editing 通道不重复计账；刀k384/document.write 挂账不接）边界见入口文档
  Support Envelope。暂无在飞碰撞。
