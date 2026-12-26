---
date: 2026-12-26
modules: engine, tooling
---

# 并行流损坏提交经 merge 传入主线——构建暴露与按对侧健康基线恢复

## 问题

本流重建 runner 时 zero-engine 报 39 个编译错（`unknown start of token`、`expected item, found /`、E0762 unterminated character literal），错误位点 `crates/engine/src/js_dom_bridge/callbacks.rs:3864` 与 `selector_match.rs:310`。文件内容呈单字符每行（含 CJK 按字节拆行），但 `git status` 判净——损坏已在 HEAD blob 内。

## 根因

1. 并行 rally 流（同一仓另一会话）在 12:48 提交 1f52fa0c3 时，callbacks.rs/selector_match.rs 携带字节转储损坏内容（+2006/+1476 行垃圾，仅前 10 行为健康代码：注释＋3 个孤 static，无消费者）。损坏形态（每行 1 字符）指向编辑/管道事故（如逐字符写出的脚本），其流自己的构建从未编过该 blob（不可编译）。
2. 本流上轮 `git pull --rebase` 的 merge 把该损坏 blob 带进主线（merge 冲突解析选了损坏侧）；同流 13:11 的 c66b631c1 同题提交在另一条 lineage 上携带健康版（−3482 行差），其后续 docs 提交（「批量回调完整设计入档……窗口打开后实装」）自证该实现已废弃、设计入档后置——损坏块是崩溃写入的弃稿，不是待恢复的功能。
3. 本流 fmt 检查跑在 pull 之前，未触损坏文件；push 后才在下次构建暴露。

## 解决

- 定谳靠 diff 而非猜：`git log -1 -- <file>` 定位最后触碰提交；对比同题新旧两提交（`git show <c>:<file> | wc -c`＋抽样行），确认健康版存在于对侧 lineage（c66b631c1）。
- 修复禁止历史改写：`git show c66b631c1:<path>` 重定向覆盖工作树两文件，净删除 3482 垃圾行（`git diff --stat` 核对为纯删除），随本流功能提交 fix-forward。
- 全仓损坏面普查：对当日触碰文件按「短行占比」扫描（阈值 >20% 呈报后人工看 run 分布），避免只修已知两个文件漏掉第三个。CJK 短行文件（master.md 等）会有误报，看连续 run 形态排除。
- 附带判例：普查 awk 内嵌 `/{{$id:uuid()}}/` 正则的 `$` 被当锚吞掉匹配、`{` 触发 interval 语法报错——字面 token 普查必须 `grep -F`。

## 避免

- 双流共享仓：每轮 pull 后、push 前至少一次全量构建（fmt 不解析语义，E0762 类损坏只有 rustc 暴露）。
- 收到「上游提交含不可编译内容」时，先核对该流最新意图（其后继提交/docs）再决定恢复基线——废弃实现按其流最新账面，不擅自补全。
