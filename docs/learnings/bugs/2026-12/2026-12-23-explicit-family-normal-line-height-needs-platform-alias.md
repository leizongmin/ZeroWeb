---
date: 2026-12-23
modules: layout-engine, render-foundation/font, engine, wpt-runner
---

# 显式族名的 line-height:normal 要先落到 Chrome 实际字体

## 问题描述

morning.work 首页字体栈以 `"Segoe UI"` 开头，CSS 使用 `line-height: normal`。本地 1280×900 fixture 上，Chrome 标题行高 24px、条目步长 62px；ZeroWeb 分别是 20px 和 55px，900px 视口里会多露出后面的文章。

只打开历史全量开关 `ZW_PERFONT_LINEHEIGHT=1` 不能对齐：标题只从 20px 到 21px。welcome 仍走 generic `sans-serif`，全量 hhea 路径以前被记为净负。

## 根因分析

默认产品路径在没有 per-font provider 命中时，把非 Ahem 的 `normal` 收成 `floor(font-size × 1.164)`，17.6px 得到 20px。Chrome/Linux 上 `fc-match "Segoe UI"` 落到 Noto Sans；Noto Sans hhea 为 1069/−293/0、upem 1000，17.6px 按 ascent/descent 各自取整后是 19+5=24。

ZeroWeb 先前没有登记缺失的 `Segoe UI`，first available font 落到后面的 Helvetica/Arial，再解析成 Liberation Sans。即便换成 Liberation，常数比路径仍不用真实度量。reftest/product-smoke harness 原先也不加载 Noto Sans，测量会继续走 Liberation。

平台替身不能走 `@font-face` 的 `register_family_alias`：那条路径会把族名标成 webfont，dormant 行高度量也会跟着打开。

## 解决方案

Linux 在平台字体和 harness 加载完成后，把尚未安装的 `Segoe UI` 接到已加载的 Noto Sans Regular/Bold，且不写入 webfont alias 集合。`line-height:normal` 默认只对 first available 的显式族名读取取整后的真实行度量；generic 关键字和未解析列表仍用 1.164。`ZW_PERFONT_LINEHEIGHT=1` 仍打开含 generic 的全量路径，`=0` 回到旧常数比。

回归测试锁定 morning 栈 17.6px 行盒为 24px，generic `sans-serif` 仍为 `floor(17.6×1.164)=20`。welcome 的 generic 路径像素差保持不变。
