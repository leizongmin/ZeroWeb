---
date: 2026-12-19
modules: engine
---

# 裸 `git diff` 冻结刀面补丁在 staged 态产空串——d41d8cd 是「基线错了」不是「内容没了」

## 问题描述

多席位共树 rally 中冻结刀面补丁用 `git diff -- <files> > patch`，得到 0 字节文件（md5 `d41d8cd98f00b204e9800998ecf8427e`＝空串指纹）。操作者据此误判「刀面被并行轮 checkout 回退丢失」，准备做恢复动作，且空写共享 /tmp 中性名补丁路径，差点污染兄弟席冻结件。同一时刻 `git status --porcelain` 首列显示 `M `（staged），两处证据表面上互相矛盾。

## 根因分析

裸 `git diff` 比较的是 **worktree vs index**，不是 HEAD。索引在并行轮／guard 扫描窗／pull --rebase 残留中被 stage 过刀面后，worktree==index，裸 diff 恒空；此时 index≠HEAD，`git status` 首列 `M ` 与「diff 为空」并存＝staged 态特征。HEAD/index/worktree 三态可以两两不同：worktree==HEAD（`git diff HEAD` 空）、index==刀面（`git diff --cached` 非空）、worktree==index（裸 `git diff` 空）同时成立。同理，A 臂还原用裸 `git checkout -- <files>` 是从 **index** 拷贝——staged 态下等于 no-op 假还原，构建出的「净 HEAD 臂」实际仍是刀体字节。

## 解决方案

- 冻结补丁一律 `git diff HEAD -- <files>`，md5 锚定后用 `git apply --check` 回验非空可 applying。
- 空串 md5 `d41d8cd98f00b204e9800998ecf8427e` 是「比较基线选错」信号，不是「内容丢失」信号；先做 HEAD/index/worktree 三态对账（`git diff HEAD --stat`、`git diff --cached --stat`、`git status --porcelain` 首列）再动任何恢复动作。
- A 臂构建前双侧还原：`git checkout HEAD -- <files>`（显式 HEAD 源），随后用字节锚 grep（刀面独有标识符）验证 A 臂二进制确为净字节。
- 多席共树下 /tmp 冻结件用带席标路径（如 `/tmp/<k号>-<席标>-knife.patch`），不写兄弟席可能占用的中性名路径。
