# HTML 新特性语义 — html/semantics 新近规范面（html-semantics-compat 后继）

**版本**: v1.0
**日期**: 2026-12-19
**状态**: Active（已立项——缺口面接管；尚未点火）
**执行模式**: WPT 驱动（上游真实用例为验收标尺）+ 语义修齐；轻量修复优先
**父目标**: `docs/goal/zero-web.md`（真实可用浏览器——HTML 语义面）
**前驱**: `docs/goal/archive/html-semantics-compat.md`（2026-12-19 判 DONE 归档，缺口面移交本 goal）

> **▶ 拆分动机（2026-12-19 用户拍板）**：前驱 goal 判 DONE 归档时，DC-2 余案盘点
> （s1026 六窗列）中「实现缺口面」约 200 keys 不随归档灭失——三族新近规范特性为
> 部分实现＋通过率恒值挂账。用户拍板：归档前驱＋缺口面立后继 goal 继续追。

> **▶ 基线事实（2026-12-19 实测锚点，源自前驱 s1026 DC-2 盘点＋源码现读）**：
> - **customizable select 谱系（forms，~150 keys 恒值挂账）**：engine shim/dom 有
>     部分面——picker 打开态无运行时信号（`crates/dom/src/query.rs:334`）、静态近似
>     恒 false（`query.rs:1598`）、selector 先验门（`query.rs:3360`）、shim
>     `crates/engine/src/js_dom_shim/part04.js`。
> - **dialog closedby 族（interactive-elements，~34 keys 恒值挂账）**：closedBy
>     反射与 close-request 面已有实现与测试，corner cases 挂账（WPT
>     dialog-closedby-corner-cases 29F 毒化链，`crates/engine/src/dom_bridge_tests.rs:1617`）。
> - **img current-pixel-density 面（embedded-content，~13 keys 恒值挂账）**：管线
>     `crates/engine/src/pipeline/extract.rs` 与 shim `part04.js` 有部分实现
>     （tests `part88.rs`/`pipeline.rs`）。

---

## Mission

以前驱已导入的 WPT `html/semantics` 真实用例为验收标准，把三族新近规范特性
（customizable select / dialog closedby / img current-pixel-density）从「部分实现＋
恒值挂账」推进到逐族收口。分阶段里程碑校准执行预期：

| 阶段 | 目标 | 说明 |
|---|---|---|
| M1 | 基线与缺口精查 | 逐族 keys 清点（字节读口径）＋ shim/bridge 现状对照表落 master.md |
| M2 | customizable select 族 | 最大杠杆（~150 keys），优先切片 |
| M3 | closedby＋img density 族 | ~47 keys 收尾 |
| M4 | 总收口归档 | 按 docs/goal/README.md §4 DONE 判定 |

**关键约束**：验证基于前驱已导入的上游 WPT 真实用例（不允许手写 inline 用例替代或
充数）；修复附常驻 WPT/reftest 或等价本地测试，与修复同一提交。

---

## Support Envelope

### 在范围内

| 领域 | 具体内容 | 说明 |
|------|----------|------|
| engine shim | 三族元素 IDL 面/状态机语义/反射 | part 系 JS 语义，轻量优先 |
| dom | 选择器面（`:open`/`:closed` 等）与文档状态 | 不碰 parser 核心与布局 |
| bridge/engine tests | 逐刀注册直测（承前驱 js_dom_bridge 惯例） | 随伴注册直证 |

### 排除（明确不在范围内）

- **picker 原生 UI 视觉与布局差异** — rendering-compat 域
- **iframe 浏览上下文树** — navigation-compat M3 门控域
- **触 DOM parser 核心的深结构改动** — 单独立项征询（承前驱约束）

### 依赖约束（run-rules §9 碰撞管理）

- **与 rendering-compat**：布局/绘制差异记账回流，本 goal 不越界修渲染
- **与 wptfyi-html 通道流**：html/editing 等通道域归其管，本 goal 不重复计账；
  刀k384 8-pin／document.write execution-timing 3 键挂其 lane，本 goal 不接
- **与 css-parser 流**：CSS 解析面零交集

---

## Done Criteria

- **DC-1** 三族基线表（逐族 keys 数、现行 pass/fail，字节读口径＝s982 判例承）落
  `master.md`，与前驱 s1026 盘点数字对账
- **DC-2** 逐族收口（承前驱判据口径：分级通过率不再下行两个连续轮次＋余案归因挂账
  四分类：真回归待修/intended 期望更新/域外/上游用例问题）
- **DC-3** 回归账本纪律：`make test` 全绿、`make reftest` 零回归、修复刀逐笔附常驻测试

## 里程碑

M1 基线与缺口精查 → M2 customizable select 族（最大杠杆）→ M3 closedby＋img
density 族 → M4 总收口归档。

## Final Output Protocol / Document Control

- 每轮进展只写 `<name>/master.md` 与 `evidence/`；**入口文档不每轮重写**（承
  docs/goal/README.md Active 期纪律——此前驱的偏差教训如实记，本 goal 不再犯）
- DONE 判定按 docs/goal/README.md §4（DC 逐项有据＋cargo build/test/clippy 全过＋
  master.md 自洽）；归档按 §5 检查清单
- 里程碑完成 → 过程与证据写入 `archive/`（只追加不修改）

## 启动

`rally run docs/goal/html-new-feature-semantics.md -w <repo-root>`；首个点火轮可
同步补编号 fetch 脚本（tests/wpt-runner/scripts/goals/）与 `scripts/rally-goal-*.sh`
启动器（现无需新语料导入，前驱套件已含三族用例）。
