---
date: 2026-12-27
modules: compositor, build
---

# 门禁解除瞬间会批量暴露积压 integration 红—— blade 证据必须含最贴近 integration 套件

## 问题描述

2026-12-27 收口 fmt 门债（04d4acb6a）解锁 make test 后，workspace 腿首红落在
`compositor_gpu_scroll_transform_rasterizes_scrolled_viewport`（scroll_y 回读 0.0 ≠ 8.0）。
该红与收口提交无关（checkout 到 04d4acb6a^ 仍红），真凶是当天早些时候的
450e9d9f3（刀㊼ 滚动钳制改图元底界语义）：该刀提交信息写「compositor 45 测试全绿」，
但 45 = `--lib` 单测数；断言旧契约的 integration 套件 `--test frame_flow` 没跑过。

## 根因分析

两层叠加：

1. **门禁遮蔽窗**：T58 fmt 门是 make test 第一腿且硬阻全树。自 e71ab6753（兄弟流入站
   未格式化文件）落地起，fmt 腿秒红退出，workspace 测试腿从未执行——遮蔽窗内落地的
   任何契约变更都不会被 integration 套件撞到。门禁解除瞬间，窗内所有变更一次性暴露。
2. **证据套件错位**：blade 提交验证跑了 `cargo test -p zero-compositor --lib`（45 绿），
   但改的是 IPC/合成器行为，契约断言在 integration（frame_flow 29 测）。lib 单测绿
   ≠ 契约不破。

## 解决方案

- blade 触及某子系统行为时，验证必须显式点名最贴近的 integration 套件
  （compositor → `--test frame_flow`），`--lib` 数字不能当全绿证据写提交信息。
- 解除硬阻门禁时预期一批「积压红」：先对每个红做 checkout A/B 定引入提交
  （`git checkout <gate收口>^` 重跑单测，秒级排除收口提交自身），再归因修复；
  不要默认收口提交是凶手。
- 契约变更刀若使旧 integration 断言失效，同一刀内必须同步改写该断言并保留其
  原本守护的回归面（本例：旧测「超文档滚出白底」在钳制语义下不可达，改写为
  高内容夹具继续守「重光栅 vs 位图平移黑洞」），另补一枚钉新契约的测试
  （`compositor_scroll_transform_clamps_to_paint_content_bottom`）。
