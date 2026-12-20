---
date: 2026-12-01
modules:
---

# temp index 手术提交的树基竞态与修复配方

## 问题

共享工作树上用 `GIT_INDEX_FILE` 临时 index 做文件级手术提交（只提交自己的收账块、不卷入他流 staged 内容）时，提交树与父提交可能来自不同的 HEAD 代际：`git read-tree HEAD` 取了旧 HEAD 的树，随后他流在本仓提交推进 HEAD，`git commit` 再以**新 HEAD** 为父提交——产物是一个"树回滚他流刚落库内容"的提交（diff 对新父显示大面积删除）。本例（2026-12-01 k213 收账）中该提交短暂成为 HEAD，使并流仲裁者误判「k212 face 被剥除」并触发 push 前硬门。

## 根因

- temp index 的树基（read-tree 的 HEAD）与 commit 的父（提交瞬间的 HEAD）是两个独立读取点，中间无任何一致性检查。
- 共享仓多流并发提交窗口以分钟计，`read-tree → update-index → commit` 三步间 HEAD 完全可能位移。
- `git commit` 不校验 temp index 树是否包含父提交树的内容——它只是把 index 写成树。

## 解决方案

1. **提交前重验父代**：commit 前重新 `git rev-parse HEAD` 并与 read-tree 时的基对比；不一致则重建 temp index（read-tree 新 HEAD 再 update-index）。或多步链放同一 bash 调用内一气呵成，压缩窗口但不消灭。
2. **树基显式化**：read-tree 用解析好的具体 hash（`git read-tree <sha>`）而非符号名 `HEAD`，父提交用 `git commit-tree <tree> -p <sha>` 显式给——两代际由同一变量锚定，结构性消除竞态：
   ```bash
   BASE=$(git rev-parse HEAD)           # 发射前定锚
   GIT_INDEX_FILE=… git read-tree "$BASE"
   GIT_INDEX_FILE=… git update-index --add --cacheinfo 100644,<oid>,<path>
   TREE=$(GIT_INDEX_FILE=… git write-tree)
   NEW=$(git commit-tree "$TREE" -p "$BASE" -m "…")
   git update-ref refs/heads/main "$NEW"   # 原子换枝
   ```
3. **提交后核 diff 形状**：`git show --stat HEAD` 必须只含预期文件、预期增删方向（本例应为 +11/−0 纯插入）；出现大面积删除即为树基竞态现场。
4. **事故修复**（未 push 时）：`git update-ref refs/heads/main <好提交>` 退枝（不触共享 index/worktree），再以正确树基重建提交；坏提交仅 reflog 可考。已 push 则需显式披露并按仓库规则处理，禁止 force push。
5. **手术收尾主 index 对齐**（k214 判例，2026-12-01 晚）：首次试手失败改走 temp index 重建后，**主 index 常被留在旧基树态**——本例坏 graft 弃用后主 index 仍持旧基 blob（staged 形＝对 HEAD 纯回滚他流刚落库 docs −52/−2/−4，与坏 graft diff 逐位吻合），下一裸 commit 者即复发回滚。收尾必做二者之一：受影响路径 `git restore --staged`（index:=HEAD，worktree 不触、内容零变化），或 `git status --porcelain` 三方对账确认 staged 区不含「对 HEAD 纯删除他流内容」形；发现即排并在共享 NOTES 留痕（多化身可能同时排雷，checkout HEAD -- 与 restore --staged 在 worktree==HEAD 时幂等收敛，无害）。

## 关联判例

- 同轮相邻坑：以他流块头行为 `old_string` 的 Edit 会把该行一并替换掉——插入自己的收账块时 new_string 必须回补锚行（本例吞掉 k210 块头致其账体孤儿化）。
- 守卫临时 index（lei-pre-commit-guard 隔离扫描）同样以 HEAD 为基扫描，若扫描与 commit 间 HEAD 位移，OID 三方对账（扫描 blob vs `git ls-tree HEAD`）会暴露代际错位，应视为扫描失效重扫。
