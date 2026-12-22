---
date: 2026-12-22
modules: tests/wpt-runner, tooling
---

# 电池 judge GONEF 超预期脸数：真治愈／截尾假 GONE／回归三形分辨

## 问题描述

k495c 电池 judge 报 sanitizer 域 GONEF=5，而 expect_gone 门期望恰 3（目标修复脸）→ JUDGE-FAIL。若按「门破＝回归」ABORT，会丢弃一个零回归的修复刀；若按「抖动豁免」直接落库，又漏掉了对多出 2 脸的归因义务。

## 根因分析

GONEF 超预期有三种成因，形态不同，处置不同：

1. **真治愈脸**（本轮实况）：修复刀的机制域覆盖面大于 expect_gone 名单的构造域。part06 `#id` 简形匹配修的是「ccf 产物查询失明」机制，全语料所有同机制脸一并翻绿——预期名单只列了 solo 目标页的 3 脸，兄弟页的 2 张同机制脸不在列。双臂 ×10 页级对照实证：A 臂恒红、B 臂恒绿＝修复因果，非抖动。
2. **页级截尾假 GONE**：某页在 B 腿超预算截尾→尾部判定行缺失→A 腿同页 Fail 假计 GONE。本轮 TT-CPO 页 ×1 截尾（B 缺 19 P 行＋1 Timeout）属于此形；GONE 面名按页归属即可分辨（截尾脸必集中在超时页）。
3. **真回归**：NEWF>0 或非修复域出现 GONE。本轮三域 NEWF=0、dom/tt 全恒等，排除。

账目自洽核验是分辨的第一道门：`P_B = P_A + 翻脸数 − 截尾缺行数`（3583＋5−19＝3569 ✓）。账目对不上才需要怀疑日志截断或 judge 本身。

## 解决方案

- judge FAIL 时先做 face 级 multiset diff 取 GONE 脸名＋页归属，再按三形分派；expect_gone 门偏窄（漏列同机制脸）是 FAIL 的常见假因，不等于回归。
- 真治愈脸定谳用双臂同乘数（×10）页级对照：A 恒红＋B 恒绿＋零 NEWF ＝ 修复因果；页级截尾用双臂 ×10 全绿证伪挂死。
- expect_gone 名单应从修复机制域推导（全语料同机制脸），而非只从 solo 目标页脸集；或把门放宽为「GONE ⊇ 预期脸 且 多余脸经逐页归因」。
- 相关：`judge-multiset-diff-two-traps`、`failset-identity-needs-pass-timeout-count-gates`（整页挂死假绿门）。
