---
date: 2026-12-21
modules: zero-wpt-runner, tests/wpt-runner
---

# Census 长窗跨流 pull 劈字节代：收账须按 reflog 分代勘验

## 问题描述

k478 十域 census（`scripts/k478-census.sh`，串行 ~106 min）发射即印门通过（START 行 runner md5 e6d788c8），收尾 marker-check 却报首尾 md5 恒等门破（e6d788c8→03a43d86）。初判容易误归「同输入跨重建 md5 非确定性漂移」（12-10 recalib 在册先例），从而把十域读数当作单字节代快照收账。

## 根因分析

census 窗对兄弟 rally 流没有静默约束：03:45:15（dom 腿在跑中段）兄弟流在本 clone `pull --rebase` Fast-forward 带入刀 k486 的 engine shim 改动（part03.js/part06.js，`include_str!` 进 release bin 的构建输入）；dom 腿尾/shadow-dom 腿头边界（04:20:32）下一腿 make 做 staleness 检查时以新输入重建。结果：dom 腿＝发射字节（e6d788c8），其余九腿＝k486 后字节（03a43d86），START 行的 `HEAD=a3c9f9e06` 标签只代表发射意图而非全程树内容。marker 签名（k467r5/k460s3D1）两代恒等掩盖了输入变化——marker 只钉特定刀面，不钉全树。

## 解决方案

- **收账勘验顺序**：先 `git reflog --date=iso` 对齐腿时间线与 HEAD 移动点，再看 bin mtime 落在哪两腿边界，`git diff --stat <start>..<pulled>` 确认被 pull 内容是否含 bin 构建输入（engine/runner 码 vs docs）；确认后才决定按单代收账还是分代收账。
- **分代收账口径**：各腿标注字节代；跨代比较的误差界用中窗落地刀的自报电池收据（本例 k486＝跨腿净 +14P 零 P2F）封顶，超出误差界的Δ才做归因。
- **预防**：census/全量对账发射时在控制面声明窗边界（起止+HEAD+bin md5），兄弟流见声明则 defer pull；未声明时收账按 reflog 分代。marker 印门只证明特定刀面在场/缺席，不证明全树字节恒等，不能替代 md5/reflog 勘验。
