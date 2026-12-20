---
date: 2026-12-05
modules: tests/wpt-runner, wptfyi-html
---

# spec 文本与 WPT 测试期望矛盾时按 WPT 契约落 Chrome 形——wptfyi-cache 快照是浏览器实测权威记录

## 问题描述

刀189 勘界 window-open-popup-behavior 26F：`window.open(url, name, "X,noopener,noreferrer,popup")` 打开的窗，HTML spec 文本步序（noopener/noreferrer 先移除、check-if-a-popup-window-is-requested 见 `popup` 键即按值）判为 popup；但 WPT 测试期望 tab（六 BarProp 全 visible）。两权威矛盾，实现方向不明。

## 根因分析

- 这类矛盾不是测试写错：WPT 大量行为测试按 Chrome 实测行为编写（本案 author masonf@chromium.org），spec 文本更新与引擎实现存在已知漂移带。Firefox 25/51（分歧侧）恰好落在 spec 字面行为上。
- 得分契约是 WPT harness 的断言期望，不是 spec 文本——按 spec 字面实现会把 Chrome 绿案做红。
- Chromium 源码链（create_window.cc `ParseWindowFeatures`→`page->SetWindowFeatures` 原样透传、bar_prop.cc `visible() = !is_popup`）读到底也没有 noopener 压制层——压制发生在 content 层/浏览器窗型选择处，源码取证未必总能闭环。

## 解决方案与避免方式

- **裁决顺序：wpt.fyi 实测 > spec 文本字面 > 源码推理**。本地 `tests/wpt-runner/wptfyi-cache/summary-{chrome,firefox,safari}.json`（runs.json 带浏览器版本/WPT rev/run 日期）直接给该页 `s`/`c:[passed,total]`——本案 Chrome 158 stable `c:[51,51]` 一锤定音，无需拉远端。
- 核对本地测试页与上游 rev 一致性（`raw.githubusercontent.com/web-platform-tests/wpt/<full-rev>/<path>` diff）后再引用快照结论，防止测试页漂移导致张冠李戴。
- 实现注释如实记录偏差（"spec 文本与 Chrome 实测相反，按 WPT 契约落"＋链接），不假称 spec 如此；后续 spec 演进时可 grep 该注记回勘。
- 取证通道细节（代理、端点、per-test message 直键）见 [wpt.fyi 上游取证通道](../../platform/2026-11/2026-11-04-wpt-fyi-upstream-evidence-recipe.md)；本案补的是"浏览器实测作 spec 分歧裁决源"这一用法。
