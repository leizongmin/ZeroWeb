---
date: 2026-12-22
modules: wpt-runner, testing
---

# wpt.fyi 逐子测判定的取数链

## 问题描述

做 WPT 兼容对账时需要某测试页在真实浏览器的逐子测 status 与断言消息作上游
Oracle（判定「本仓 FAIL 是否上游同形」）。wpt.fyi 的 API 组合不直观：
`/api/results?run_id=...` 报 51 字节错误，带 `revision`/`paths` 参数的
`/api/runs` 返回混入单测小 run 且 revision 过滤不严格，直连存储桶按旧式
地址取 blob 恒 NoSuchKey（2026-12-22 mc Family A 取证实测）。

## 根因分析

- wpt.fyi 对每个 revision 分 shard 跑大量 run；带 paths 过滤会命中与目标页
  无关的最新小 run（如 webmcp 单测 run，墙钟仅 21s），revision 参数也不保证
  严格过滤——不能按参数直接选 run，必须按 summary 内容筛。
- `*-summary_v2.json.gz` 实为明文 JSON（后缀骗人），键带前导斜杠
  （`/html/...`），紧凑格式 `{"s":"O","c":[pass,total]}`。
- per-test blob（含每子测 status+message）已迁到按 full revision hash +
  完整 platform 串寻址的新键位，旧式 paths/短 rev 地址失效。

## 解决方案

1. `GET https://wpt.fyi/api/runs?products=chrome,safari,firefox&max-count=100`，
   不带 revision/paths；响应含每 run 的 `results_url` 与 `raw_results_url`
   （后者是全量 report.json，巨大勿拉）。
2. 批量下载 summary（`-P 3` 温和并行；`-P 12` 经 socks 网关会全灭），
   按目标页路径 grep 筛出覆盖该页的 run，并用 `c` 的 total 对齐子测总数。
3. 从命中 run 的 `results_url` 取 platform 串，拼
   `storage.googleapis.com/wptd/<full-rev>/<browser-ver>-<os>-<platform-sha10>/<test-path>`
   取 per-test blob，内含每子测 status+message 即 Oracle 判定原文。
4. 与本仓 runner 日志的断言消息做逐字节对比即可定谳「上游同形／本仓特有」；
   例：mc Family A only-start 18 脸 Chrome 162 断言消息与本仓 18/18 逐字节
   恒等 → 上游同形不可刀（证据
   `docs/goal/wptfyi-dom/evidence/k514-familyA-onlystart-oracle.txt`，
   gitignored 不入库）。

注意：fetch 前 `source ~/use-proxy.sh`；部分浏览器可能整体未实现目标特性
（如 Safari 259 无 template-for，414/414 全 FAIL），单浏览器全 FAIL 时无
Oracle 资格，需换浏览器。
