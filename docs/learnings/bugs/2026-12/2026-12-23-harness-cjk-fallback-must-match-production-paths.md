---
date: 2026-12-23
modules: tests/wpt-runner, render-foundation
---

# product-smoke 的 CJK 回退必须覆盖生产环境已有的系统字体

## 问题描述

WPT 全量通过率已经很高时，morning.work 仍明显缺中文。product-smoke 的 struct-check 仍可通过，因为结构检查不看字形。本机没有 `NotoSansCJK-Regular.ttc`，但有文泉驿和 Noto Sans SC。生产路径 `platform_fallback_font_paths` 会加载这些字体，reftest/product-smoke 的 harness 却只找 NotoSansCJK 和少量 macOS/Windows 路径。

## 根因分析

harness 与生产字体清单分叉。缺字页的中文变成空白或 .notdef，行宽和折行也跟着变。只看 class 计数或行数，会把缺字页判成通过。

`NotoSansCJK-Regular.ttc` 的 SC face 由 `ZW_CJK_FACE_INDEX` 选择。文泉驿、Droid、NotoSansSC 不是同一集合，不能套用 face index 2。

## 解决方案

harness 的 CJK 候选补上与生产一致的 NotoSansSC、文泉驿路径，并保留本机可用的 Droid fallback。非 NotoSansCJK 文件固定加载 face 0。product-smoke 增加 `--require-cjk`：页面含 CJK 且回退链给不出非 .notdef 字形时直接失败。morning 文章页和首页同时对照 Chrome oracle，缺字不能再靠结构门假绿。
