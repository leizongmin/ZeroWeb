---
date: 2026-12-16
modules: wpt-runner,tools
---

# wpt 面板化石段——标签级联 +1/轮滚装冻结事实段造成代际分歧

## 问题

kb555（R171，2026-12-16）发射后判读发现：部署 `join.sh` 的 md5-chain 面板头段叙述与実况全面错位——
面板说窗基 `fd9b189f7`、装配/收账在 L1244/L1245、三刀 `93c57ab20/c5b871742/b80f42b36`、
「476代 binding 658e30cc/138,160,880」、kb553 六面 54.13s→kb554 六面 58.37s、sanity 三十九连、
founding 臂 NEW-GEN-477；実况是窗基 `2a29c36af`、L1263/L1264、三刀 `e66b5ad76/6c87dc1f2/922f3160c`、
binding 链 471代 `49cb51a1`→472代 `80dc5da0`→473代 `2e25f040`、kb553 実 build 1m02s、kb554 十面 1m17s、
sanity 五十连、実 gen 473。面板代与実 gen 分歧 +4。更深的化石层（R102-era `REPLAY487`）同面板共存。

## 根因

mkgen 装配链的 authored roll 惯例把一批计数标签（NEW-GEN-N、N代、kbNNN、RNNN、演数）每轮 +1 级联，
但**事实段**（窗基 hash、ledger 行号、binding md5/size、build 面数/时长）没有同步重写——它们停在最后一次
実況 authoring 的轮（kb545-era，L1245 `fd9b189f7`）。此后每轮复制时只有标签前进，形成「标签看起来是现读、
事实是十轮前」的化石段。代际分歧 +4 恰等于十轮中実 founding 命中数（5）与轮数（10）之差：
级联假定每轮 +1，実际 founding 只在命中轮进位。

锚定法（可复用的识别手段）：面板值 = 某条历史 ledger 行の実值 + 标签偏移 N。本轮即由
L1245「kb544 58.37s」実值对上面板「kb554 六面 58.37s」识破（58.37s 是 kb544 の実 build 时长）。

## 解决

- 実測判读权威不变：md5 池 ×4 uniform、diff numstat、F 池、build log、committed ledger；面板自載
  「判代臂以 pre.md5 权威自动覆盖」優先級条款，判读只信実測产物，不信面板叙述。
- kb555 收账（L1265）以勘形笔记录化石层全锚点；R172 装配起执行义务：**事实段以当轮実況重写，
  純計数标签才允许 +1 级联**。
- founding 段 comparator 用 one-back 惯例：「pre md5 ≠ (N−1)代 binding <prior md5/size>」
  （L1261「≠470代 d1b7541a」/L1263「≠471代 49cb51a1」同形）。kb555 的 (17,0) 段曾在 kb554→kb555 roll 中
  md5/size 冻结而 label +1（「472代 49cb51a1」错配），修正笔只把 label 改回 471 恢复配对，comparator 仍为二背——
  正确形是「≠ 472代 80dc5da0/138,172,296」；R172 重写时以 473代 `2e25f040/138,184,168` 为 comparator。
