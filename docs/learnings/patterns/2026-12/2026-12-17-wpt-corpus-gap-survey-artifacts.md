---
date: 2026-12-17
modules: wpt-runner
---

# WPT 语料缺口勘形的三重 artifact 陷阱与对账配方

## 问题描述

以「Chrome summary 分母 ∩ 本地语料缺席」估算可导入语料缺口时，k418 勘形得 616 文件/5,676 子测试，k419 逐项核证后真面只剩 ~300 文件/2,172 子测试（其中过半还是 post-pin）——直接按原始缺口排 fetch 会拉到一堆已在库文件的别名、xhtml 记账面和 pin 上不存在的文件。

## 根因分析

三个系统性 artifact：

1. **生成变体名**：wpt.fyi summary 的 `.any.html`/`.any.worker.html`/`.any.sharedworker.html`/`.window.html` 是 wptrunner 从 `.any.js`/`.window.js` 源生成的执行形态名；本地语料存的是源文件。按字面路径交集会把「源在库、变体名不同」计成缺席。
2. **query 变体键**：summary 分母把 `page.html?variant` 记为独立路径；本地文件只有基名。基名在库则该键非缺口（runner 的 variant 展开会在腿里生成对应键）。
3. **summary rev ≠ 语料 pin rev**：summary-chrome.json 的对账 revision（如 5897dd7e32/c154e12b61）晚于语料拉取 pin（31597693）。上游 pin 后新增的文件（新特性 tent/2D 变体等）在 summary 里全在、pin 树里全无——「缺口」实为上游漂移，`fetch_dir_html` 按 pin 列目录会 404 或漏列。

## 解决方案（对账配方）

1. 变体名映射：den 路径按后缀规则（`X.any.worker.html → X.any.js`、`X.window.html → X.window.js`、`.any.html → X.any.js`）还原源路径再求交集；`.xhtml` 与 query 基名在库键直接剔除。
2. pin 核证：对候选文件按目录调 contents API（`?ref=<pin>`，带 GITHUB_TOKEN），API 404 的目录＝post-pin，与 pin 缺口分开列账。
3. post-pin 导入决策：DC 类固定验收线（线值固定、分母随 weekly 漂移）下，post-pin 文件的 Pass 仍计净值——按与 weekly 对齐的 revision（wpt.fyi aligned run rev）整目录补拉，与记账分母同 rev 不漂；记 pin 纪律差异于 goal 控制面。

案例：evidence/2026-12-17-k419-semantics-import-wave.md（本地）。
