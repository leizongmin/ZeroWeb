---
date: 2026-12-07
modules:
---

# mod 声明与新建文件分离入库：git add 遗漏造成远端编译必挂

## 问题

R5600 提交（46dbfa871）引入两个新模块文件但均未 `git add`：`crates/engine/src/paint/painter/gap_rules_grid.rs` 与 `crates/css-parser/src/values/parse_rule_behavior.rs`。mod 声明随宿主文件入库而文件本身不在库里——本地构建/全量测试全部通过（工作区文件在场），push 后 origin/main 新克隆编译必挂（E0583 file not found for module）。事故在下一刀提交前盘点工作区时发现。

## 根因分析

- 提交流程按「改动文件」归集 `git add`，而本次手术横跨 15 个已跟踪文件＋2 个新建文件；新建文件的 mod 声明落在宿主（已跟踪）文件里，`git status` 的 staged 区看不到缺失。
- pre-commit guard 扫描**暂存区**，暂存区没有的东西它无从报警；全量验证跑在工作区（未跟踪文件在场），三道关全部绿灯。泄漏点只剩「提交对象 vs 工作区」的差集，没有任何一道门检查它。

## 解决方案

- 提交前（或 push 前）加一步 mod 声明完整性审计：遍历提交树中所有 `mod x;`/`pub mod x;`，按 Rust 模块搜索规则核对目标文件是否同树。注意两条规则：
  - `dir/file.rs`（stem 非 mod/lib/main）里的 `mod x;` 找 `dir/file/x.rs`，不是 `dir/x.rs`——按目录直查会假报 80+。
  - `#[path = "..."]` 相对宿主文件目录，含 `../` 需归一化后再查（否则 build-support 这类误报）。
- 更简单的等价检查：`git status --short | grep '^??'`（untracked 列表）人工核对是否含应入库源码——新建文件几乎必然出现在这里；运行产物（payload/result）留在 untracked 是常态，逐个判断。
- 修复走下一刀提交同带补交，不单独重构漏交文件的历史字节态（下一刀已改动该文件时，重构前态有漂移风险且无行为收益）。

## 验证

全仓 HEAD 树审计脚本确认恰 2 缺口；修复批（R5601 提交）后重跑审计为 0。
